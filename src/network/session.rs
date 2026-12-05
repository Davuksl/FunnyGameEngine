//! Co-op session: one host (authoritative for props, score and the clock) and up to
//! seven clients. Each client simulates its own player movement locally (so it feels
//! instant) and reports it; grabs / throws / punts are sent as actions and resolved
//! by the host. The host streams snapshots of every prop ~20x a second.
//!
//! Hey core dev: the host pushes props out of the way of remote players with
//! `FunnyPhysicsWorld::push_with_box` - remote players are kinematic boxes, not bodies.

use crate::game::crate_rush::{CrateRush, GameEvent, PlayerView, RoundState, SPAWN_FEET};
use crate::game::player::{Player, CROUCH_HALF_HEIGHT, PLAYER_HALF_WIDTH, STAND_HALF_HEIGHT};
use crate::map::rebuild_physics_from_entities;
use crate::model::{Entity, EntityType};
use crate::network::protocol::*;
use crate::network::transport::{PeerId, Transport};
use crate::physics::FunnyPhysicsWorld;
use cgmath::*;
use std::collections::HashMap;

const SNAPSHOT_RATE: f32 = 20.0;
const STATE_RATE: f32 = 30.0;
const HELLO_RETRY: f32 = 1.0;
const TIMEOUT: f32 = 12.0;
const SMOOTHING: f32 = 18.0; // higher = snappier remote motion

pub fn entity_type_to_u8(t: &EntityType) -> u8 {
    match t {
        EntityType::Standard => 0,
        EntityType::DestructibleCrate => 1,
        EntityType::WaterBottle => 2,
        EntityType::WaterPlane => 3,
        EntityType::RagdollBone => 4,
        EntityType::Structure => 5,
    }
}

pub fn entity_type_from_u8(v: u8) -> Option<EntityType> {
    Some(match v {
        0 => EntityType::Standard,
        1 => EntityType::DestructibleCrate,
        2 => EntityType::WaterBottle,
        3 => EntityType::WaterPlane,
        4 => EntityType::RagdollBone,
        5 => EntityType::Structure,
        _ => return None,
    })
}

/// Eye position and look direction for a networked player state.
pub fn view_of(p: &PlayerState) -> (Vector3<f32>, Vector3<f32>) {
    let half = if p.crouched { CROUCH_HALF_HEIGHT } else { STAND_HALF_HEIGHT };
    let eye = Vector3::from(p.position) + Vector3::new(0.0, half - 0.12, 0.0);
    let (sp, cp) = p.pitch.sin_cos();
    let (sy, cy) = p.yaw.sin_cos();
    (eye, Vector3::new(cp * cy, sp, cp * sy).normalize())
}

/// Spawn point for a player slot, spread out so people don't spawn inside each other.
pub fn spawn_for(id: PlayerId) -> Vector3<f32> {
    let offset = (id as f32 - 3.5) * 1.4 * if id == HOST_PLAYER { 0.0 } else { 1.0 };
    Vector3::new(SPAWN_FEET[0] + offset, SPAWN_FEET[1], SPAWN_FEET[2])
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Offline,
    Host,
    Client { host: PeerId },
}

#[derive(Debug, Clone)]
pub struct RemotePlayer {
    pub id: PlayerId,
    pub peer: Option<PeerId>,
    pub name: String,
    pub state: PlayerState,
    /// Smoothed position for rendering.
    pub display_pos: Vector3<f32>,
    pub display_yaw: f32,
    last_heard: f32,
}

/// What the game loop needs to act on after a session update.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct SessionOutput {
    /// Host moved us (round restart).
    pub teleport: Option<(Vector3<f32>, f32)>,
    /// We were disconnected / rejected; go back to solo play.
    pub dropped: Option<String>,
    /// A client asked the host to restart the round.
    pub restart_requested: bool,
}

pub struct NetSession<T: Transport> {
    pub transport: T,
    pub role: Role,
    pub local_name: String,
    my_id: Option<PlayerId>,
    pub players: Vec<RemotePlayer>,
    /// host: entity id -> net id. client: net id -> entity id.
    entity_to_net: HashMap<u64, u16>,
    net_to_entity: HashMap<u16, u64>,
    /// client: latest prop transforms from the host, eased towards each frame.
    body_targets: HashMap<u16, BodyState>,
    last_snapshot_tick: u32,
    tick: u32,
    clock: f32,
    snapshot_timer: f32,
    state_timer: f32,
    hello_timer: f32,
    last_from_host: f32,
}

impl<T: Transport> NetSession<T> {
    pub fn new(transport: T, local_name: impl Into<String>) -> Self {
        Self {
            transport,
            role: Role::Offline,
            local_name: local_name.into(),
            my_id: Some(HOST_PLAYER),
            players: Vec::new(),
            entity_to_net: HashMap::new(),
            net_to_entity: HashMap::new(),
            body_targets: HashMap::new(),
            last_snapshot_tick: 0,
            tick: 0,
            clock: 0.0,
            snapshot_timer: 0.0,
            state_timer: 0.0,
            hello_timer: 0.0,
            last_from_host: 0.0,
        }
    }

    pub fn is_client(&self) -> bool {
        matches!(self.role, Role::Client { .. })
    }

    pub fn is_host(&self) -> bool {
        self.role == Role::Host
    }

    /// Our player slot, None while a client is still waiting for Welcome.
    pub fn local_id(&self) -> Option<PlayerId> {
        self.my_id
    }

    pub fn connected(&self) -> bool {
        !self.is_client() || self.my_id.is_some()
    }

    fn send(&mut self, to: PeerId, msg: &Message) {
        let reliable = msg.reliable();
        self.transport.send(to, &msg.encode(), reliable);
    }

    fn broadcast(&mut self, msg: &Message) {
        let bytes = msg.encode();
        let reliable = msg.reliable();
        let peers: Vec<PeerId> = self.players.iter().filter_map(|p| p.peer).collect();
        for peer in peers {
            self.transport.send(peer, &bytes, reliable);
        }
    }

    // ------------------------------------------------------------------
    // Role changes
    // ------------------------------------------------------------------

    pub fn start_host(&mut self, game: &mut CrateRush, entities: &[Entity]) {
        self.role = Role::Host;
        self.my_id = Some(HOST_PLAYER);
        self.players.clear();
        game.player_names.clear();
        game.player_names.insert(HOST_PLAYER, self.local_name.clone());
        self.assign_net_ids(entities);
    }

    pub fn connect(&mut self, host: PeerId) {
        self.role = Role::Client { host };
        self.my_id = None;
        self.players.clear();
        self.body_targets.clear();
        self.net_to_entity.clear();
        self.last_snapshot_tick = 0;
        self.last_from_host = self.clock;
        self.hello_timer = HELLO_RETRY; // send immediately
    }

    pub fn go_offline(&mut self, game: &mut CrateRush) {
        self.role = Role::Offline;
        self.my_id = Some(HOST_PLAYER);
        self.players.clear();
        game.player_names.clear();
    }

    /// Host: a peer left the lobby / disconnected.
    pub fn peer_left(&mut self, peer: PeerId, game: &mut CrateRush, entities: &[Entity], physics: &mut FunnyPhysicsWorld) -> Option<SessionOutput> {
        match self.role {
            Role::Host => {
                if let Some(i) = self.players.iter().position(|p| p.peer == Some(peer)) {
                    let p = self.players.remove(i);
                    game.release(p.id, entities, physics);
                    game.player_names.remove(&p.id);
                    self.broadcast(&Message::PlayerLeft { id: p.id });
                    let text = format!("{} left", p.name);
                    game.show_message(text.clone(), false);
                    self.broadcast(&Message::Feed { text, big: false });
                }
                None
            }
            Role::Client { host } if host == peer => {
                Some(SessionOutput { dropped: Some("The host left the game".into()), ..Default::default() })
            }
            _ => None,
        }
    }

    // ------------------------------------------------------------------
    // Host side
    // ------------------------------------------------------------------

    fn assign_net_ids(&mut self, entities: &[Entity]) {
        self.entity_to_net = entities.iter().enumerate().map(|(i, e)| (e.id, i as u16)).collect();
    }

    fn round_start_message(&self, entities: &[Entity]) -> Message {
        Message::RoundStart {
            entities: entities
                .iter()
                .filter_map(|e| {
                    Some(NetEntity {
                        net_id: *self.entity_to_net.get(&e.id)?,
                        name: e.name.clone(),
                        kind: entity_type_to_u8(&e.entity_type),
                        position: e.position.into(),
                        rotation: e.rotation.into(),
                        scale: e.scale.into(),
                        color: e.color,
                    })
                })
                .collect(),
        }
    }

    /// Host: call after `CrateRush::start_round` so clients rebuild the same world.
    pub fn on_round_started(&mut self, entities: &[Entity]) {
        if !self.is_host() {
            return;
        }
        self.assign_net_ids(entities);
        let msg = self.round_start_message(entities);
        self.broadcast(&msg);
        let teleports: Vec<(PeerId, PlayerId)> = self.players.iter().filter_map(|p| Some((p.peer?, p.id))).collect();
        for (peer, id) in teleports {
            let feet = spawn_for(id);
            self.send(peer, &Message::Teleport { feet: feet.into(), yaw: crate::game::crate_rush::spawn_yaw().0 });
        }
    }

    /// Host: views of remote players for `CrateRush::tick` (carrying held props).
    pub fn remote_views(&self) -> Vec<PlayerView> {
        self.players
            .iter()
            .map(|p| {
                let (eye, dir) = view_of(&p.state);
                PlayerView { id: p.id, eye, dir }
            })
            .collect()
    }

    /// Host: shove props out of remote players' way.
    pub fn push_props(&self, physics: &mut FunnyPhysicsWorld, game: &CrateRush, entities: &[Entity]) {
        for p in &self.players {
            let half_h = if p.state.crouched { CROUCH_HALF_HEIGHT } else { STAND_HALF_HEIGHT };
            let held = game.held_body(p.id, entities);
            physics.push_with_box(
                Vector3::from(p.state.position),
                Vector3::new(PLAYER_HALF_WIDTH, half_h, PLAYER_HALF_WIDTH),
                Vector3::from(p.state.velocity),
                held,
            );
        }
    }

    fn free_slot(&self) -> Option<PlayerId> {
        (1..MAX_PLAYERS as u8).find(|id| !self.players.iter().any(|p| p.id == *id))
    }

    fn host_receive(&mut self, game: &mut CrateRush, entities: &[Entity], physics: &mut FunnyPhysicsWorld, out: &mut SessionOutput) {
        for (peer, bytes) in self.transport.receive() {
            let Some(msg) = Message::decode(&bytes) else { continue };
            let known = self.players.iter().position(|p| p.peer == Some(peer));
            match (msg, known) {
                (Message::Hello { version, name }, None) => {
                    if version != PROTOCOL_VERSION {
                        self.send(peer, &Message::Rejected { reason: format!("Version mismatch (host v{PROTOCOL_VERSION}, you v{version})") });
                        continue;
                    }
                    let Some(id) = self.free_slot() else {
                        self.send(peer, &Message::Rejected { reason: "Game is full".into() });
                        continue;
                    };
                    let name = if name.trim().is_empty() { format!("Player {id}") } else { name };
                    let spawn = spawn_for(id);
                    let state = PlayerState {
                        id,
                        position: (spawn + Vector3::new(0.0, STAND_HALF_HEIGHT, 0.0)).into(),
                        velocity: [0.0; 3],
                        yaw: 0.0,
                        pitch: 0.0,
                        crouched: false,
                    };
                    self.send(peer, &Message::Welcome { your_id: id });
                    // Tell the newcomer who's here, then tell everyone about the newcomer.
                    let mut roster: Vec<(PlayerId, String)> = vec![(HOST_PLAYER, self.local_name.clone())];
                    roster.extend(self.players.iter().map(|p| (p.id, p.name.clone())));
                    for (pid, pname) in roster {
                        self.send(peer, &Message::PlayerInfo { id: pid, name: pname });
                    }
                    self.broadcast(&Message::PlayerInfo { id, name: name.clone() });
                    let round = self.round_start_message(entities);
                    self.send(peer, &round);
                    self.send(peer, &Message::Teleport { feet: spawn.into(), yaw: crate::game::crate_rush::spawn_yaw().0 });
                    self.players.push(RemotePlayer {
                        id,
                        peer: Some(peer),
                        name: name.clone(),
                        state,
                        display_pos: Vector3::from(state.position),
                        display_yaw: 0.0,
                        last_heard: self.clock,
                    });
                    self.send(peer, &Message::PlayerInfo { id, name: name.clone() });
                    game.player_names.insert(id, name.clone());
                    let text = format!("{name} joined");
                    game.show_message(text.clone(), false);
                    self.broadcast(&Message::Feed { text, big: false });
                }
                (Message::Hello { .. }, Some(i)) => {
                    // Their Welcome got lost or they retried early; resend it.
                    let id = self.players[i].id;
                    self.send(peer, &Message::Welcome { your_id: id });
                }
                (Message::State(mut s), Some(i)) => {
                    let p = &mut self.players[i];
                    s.id = p.id; // never trust a client about who it is
                    let pos = Vector3::from(s.position);
                    if pos.magnitude() < 1000.0 {
                        p.state = s;
                    }
                    p.last_heard = self.clock;
                }
                (Message::Action { kind, eye, dir, velocity }, Some(i)) => {
                    let pid = self.players[i].id;
                    self.players[i].last_heard = self.clock;
                    let (eye, dir) = (Vector3::from(eye), Vector3::from(dir));
                    if dir.magnitude2() < 1e-6 {
                        continue;
                    }
                    let dir = dir.normalize();
                    // Actions must come from roughly where the player actually is.
                    let (real_eye, _) = view_of(&self.players[i].state);
                    let eye = if (eye - real_eye).magnitude() < 3.0 { eye } else { real_eye };
                    match kind {
                        ActionKind::Grab => game.toggle_grab(pid, eye, dir, entities, physics),
                        ActionKind::Fire => game.primary_fire(pid, eye, dir, Vector3::from(velocity), entities, physics),
                    }
                }
                (Message::RequestRestart, Some(_)) => out.restart_requested = true,
                _ => {}
            }
        }
    }

    fn host_send(&mut self, dt: f32, game: &mut CrateRush, entities: &[Entity], physics: &FunnyPhysicsWorld, local: &Player, yaw: f32, pitch: f32) {
        for ev in std::mem::take(&mut game.events) {
            let msg = match ev {
                GameEvent::Feed { text, big } => Message::Feed { text, big },
                GameEvent::Splash { position } => Message::Splash { position: position.into() },
            };
            self.broadcast(&msg);
        }

        self.snapshot_timer += dt;
        if self.snapshot_timer < 1.0 / SNAPSHOT_RATE {
            return;
        }
        self.snapshot_timer = 0.0;
        self.tick = self.tick.wrapping_add(1);

        let mut players = vec![PlayerState {
            id: HOST_PLAYER,
            position: local.position.into(),
            velocity: local.velocity.into(),
            yaw,
            pitch,
            crouched: local.crouched,
        }];
        players.extend(self.players.iter().map(|p| p.state));

        let bodies = entities
            .iter()
            .filter_map(|e| {
                let net_id = *self.entity_to_net.get(&e.id)?;
                let b = physics.bodies.get(e.physics_body_index?)?;
                Some(BodyState {
                    net_id,
                    position: b.position.into(),
                    rotation: b.rotation.into(),
                    flags: (b.is_leaking as u8) | ((b.held as u8) << 1),
                    liquid: (b.liquid_level.clamp(0.0, 1.0) * 255.0) as u8,
                })
            })
            .collect();

        let score = ScoreState {
            round_state: match game.state {
                RoundState::Playing => 0,
                RoundState::Won => 1,
                RoundState::TimeUp => 2,
            },
            time_left: game.time_left,
            score: game.score,
            best_score: game.best_score,
            crates_total: game.crates_total as u16,
            crates_sunk: game.crates_sunk as u16,
            sinks_by_player: game.sinks_by_player.iter().map(|(k, v)| (*k, *v)).collect(),
        };
        self.broadcast(&Message::Snapshot { tick: self.tick, score, players, bodies });
    }

    // ------------------------------------------------------------------
    // Client side
    // ------------------------------------------------------------------

    /// Client: ask the host to grab / throw / punt for us.
    pub fn send_action(&mut self, kind: ActionKind, eye: Vector3<f32>, dir: Vector3<f32>, velocity: Vector3<f32>) {
        if let Role::Client { host } = self.role {
            self.send(host, &Message::Action { kind, eye: eye.into(), dir: dir.into(), velocity: velocity.into() });
        }
    }

    pub fn request_restart(&mut self) {
        if let Role::Client { host } = self.role {
            self.send(host, &Message::RequestRestart);
        }
    }

    fn client_receive(&mut self, host: PeerId, game: &mut CrateRush, entities: &mut Vec<Entity>, physics: &mut FunnyPhysicsWorld, out: &mut SessionOutput) {
        for (peer, bytes) in self.transport.receive() {
            if peer != host {
                continue;
            }
            let Some(msg) = Message::decode(&bytes) else { continue };
            self.last_from_host = self.clock;
            match msg {
                Message::Welcome { your_id } => self.my_id = Some(your_id),
                Message::Rejected { reason } => out.dropped = Some(reason),
                Message::RoundStart { entities: list } => {
                    entities.clear();
                    self.net_to_entity.clear();
                    self.body_targets.clear();
                    for ne in list {
                        let Some(kind) = entity_type_from_u8(ne.kind) else { continue };
                        let mut e = Entity::new_with_type(&ne.name, Vector3::from(ne.position), Vector3::from(ne.scale), ne.color, kind);
                        e.rotation = Vector3::from(ne.rotation);
                        self.net_to_entity.insert(ne.net_id, e.id);
                        entities.push(e);
                    }
                    rebuild_physics_from_entities(entities, physics);
                    physics.particles.droplets.clear();
                    let names = std::mem::take(&mut game.player_names);
                    let best = game.best_score;
                    *game = CrateRush::new();
                    game.player_names = names;
                    game.best_score = best;
                }
                Message::Snapshot { tick, score, players, bodies } => {
                    // Unreliable + unordered: ignore anything older than what we have.
                    if tick.wrapping_sub(self.last_snapshot_tick) as i32 <= 0 && self.last_snapshot_tick != 0 {
                        continue;
                    }
                    self.last_snapshot_tick = tick;
                    self.apply_score(game, &score);
                    self.apply_players(&players);
                    self.apply_bodies(bodies, entities, physics);
                }
                Message::PlayerInfo { id, name } => {
                    game.player_names.insert(id, name.clone());
                    if Some(id) != self.my_id {
                        if let Some(p) = self.players.iter_mut().find(|p| p.id == id) {
                            p.name = name;
                        }
                    }
                }
                Message::PlayerLeft { id } => {
                    self.players.retain(|p| p.id != id);
                    game.player_names.remove(&id);
                }
                Message::Feed { text, big } => game.show_message(text, big),
                Message::Splash { position } => {
                    physics.particles.spawn_burst(Vector3::from(position), 16, [0.2, 0.65, 1.0, 0.75], 0.1, 4.0)
                }
                Message::Teleport { feet, yaw } => out.teleport = Some((Vector3::from(feet), yaw)),
                _ => {}
            }
        }
    }

    fn apply_score(&self, game: &mut CrateRush, s: &ScoreState) {
        game.state = match s.round_state {
            1 => RoundState::Won,
            2 => RoundState::TimeUp,
            _ => RoundState::Playing,
        };
        game.time_left = s.time_left;
        game.score = s.score;
        game.best_score = s.best_score;
        game.crates_total = s.crates_total as usize;
        game.crates_sunk = s.crates_sunk as usize;
        game.sinks_by_player = s.sinks_by_player.iter().copied().collect();
    }

    fn apply_players(&mut self, states: &[PlayerState]) {
        let clock = self.clock;
        let my_id = self.my_id;
        self.players.retain(|p| states.iter().any(|s| s.id == p.id));
        for s in states.iter().filter(|s| Some(s.id) != my_id) {
            match self.players.iter_mut().find(|p| p.id == s.id) {
                Some(p) => {
                    p.state = *s;
                    p.last_heard = clock;
                }
                None => self.players.push(RemotePlayer {
                    id: s.id,
                    peer: None,
                    name: format!("Player {}", s.id),
                    state: *s,
                    display_pos: Vector3::from(s.position),
                    display_yaw: s.yaw,
                    last_heard: clock,
                }),
            }
        }
    }

    fn apply_bodies(&mut self, bodies: Vec<BodyState>, entities: &mut Vec<Entity>, physics: &mut FunnyPhysicsWorld) {
        let present: std::collections::HashSet<u16> = bodies.iter().map(|b| b.net_id).collect();
        self.body_targets = bodies.into_iter().map(|b| (b.net_id, b)).collect();

        // Props the host no longer reports were sunk/destroyed: remove them here too.
        let gone: Vec<u64> = self
            .net_to_entity
            .iter()
            .filter(|(net, _)| !present.contains(net))
            .map(|(_, id)| *id)
            .collect();
        let before = entities.len();
        entities.retain(|e| !(gone.contains(&e.id) && e.physics_body_index.is_some()));
        if entities.len() != before {
            self.net_to_entity.retain(|net, _| present.contains(net));
            rebuild_physics_from_entities(entities, physics);
        }
    }

    /// Client: ease props towards the host's latest snapshot. Runs every frame.
    fn smooth_bodies(&mut self, dt: f32, entities: &[Entity], physics: &mut FunnyPhysicsWorld) {
        let k = 1.0 - (-SMOOTHING * dt).exp();
        let by_entity: HashMap<u64, usize> = entities
            .iter()
            .filter_map(|e| Some((e.id, e.physics_body_index?)))
            .collect();
        for (net, target) in &self.body_targets {
            let Some(b) = self.net_to_entity.get(net).and_then(|id| by_entity.get(id)) else { continue };
            let body = &mut physics.bodies[*b];
            let to = Vector3::from(target.position);
            if (to - body.position).magnitude() > 4.0 {
                body.position = to; // teleported / thrown hard: snap
            } else {
                body.position += (to - body.position) * k;
            }
            body.rotation = Vector3::from(target.rotation);
            body.is_leaking = target.flags & 1 != 0;
            body.held = target.flags & 2 != 0;
            body.liquid_level = target.liquid as f32 / 255.0;
            body.velocity = Vector3::zero();
        }
    }

    fn client_send(&mut self, dt: f32, host: PeerId, local: &Player, yaw: f32, pitch: f32) {
        if self.my_id.is_none() {
            self.hello_timer += dt;
            if self.hello_timer >= HELLO_RETRY {
                self.hello_timer = 0.0;
                let hello = Message::Hello { version: PROTOCOL_VERSION, name: self.local_name.clone() };
                self.send(host, &hello);
            }
            return;
        }
        self.state_timer += dt;
        if self.state_timer >= 1.0 / STATE_RATE {
            self.state_timer = 0.0;
            let msg = Message::State(PlayerState {
                id: self.my_id.unwrap_or(0),
                position: local.position.into(),
                velocity: local.velocity.into(),
                yaw,
                pitch,
                crouched: local.crouched,
            });
            self.send(host, &msg);
        }
    }

    // ------------------------------------------------------------------
    // Per-frame entry point
    // ------------------------------------------------------------------

    /// Pump the network once per frame. `yaw`/`pitch` are the local view angles.
    #[allow(clippy::too_many_arguments)]
    pub fn update(
        &mut self,
        dt: f32,
        game: &mut CrateRush,
        entities: &mut Vec<Entity>,
        physics: &mut FunnyPhysicsWorld,
        local: &Player,
        yaw: f32,
        pitch: f32,
    ) -> SessionOutput {
        self.clock += dt;
        let mut out = SessionOutput::default();
        match self.role {
            Role::Offline => {
                // Drain so stray packets don't pile up.
                self.transport.receive();
            }
            Role::Host => {
                self.host_receive(game, entities, physics, &mut out);
                let clock = self.clock;
                let timed_out: Vec<PeerId> = self
                    .players
                    .iter()
                    .filter(|p| clock - p.last_heard > TIMEOUT)
                    .filter_map(|p| p.peer)
                    .collect();
                for peer in timed_out {
                    self.peer_left(peer, game, entities, physics);
                }
                self.host_send(dt, game, entities, physics, local, yaw, pitch);
            }
            Role::Client { host } => {
                self.client_receive(host, game, entities, physics, &mut out);
                self.smooth_bodies(dt, entities, physics);
                game.age_messages(dt);
                if self.clock - self.last_from_host > TIMEOUT {
                    out.dropped = Some("Lost connection to the host".into());
                }
                self.client_send(dt, host, local, yaw, pitch);
            }
        }
        // Smooth remote avatars (both roles).
        let k = 1.0 - (-SMOOTHING * dt).exp();
        for p in &mut self.players {
            let to = Vector3::from(p.state.position);
            if (to - p.display_pos).magnitude() > 5.0 {
                p.display_pos = to;
            } else {
                p.display_pos += (to - p.display_pos) * k;
            }
            p.display_yaw = p.state.yaw;
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::crate_rush::pool_center;
    use crate::network::transport::{LoopbackHub, LoopbackTransport};

    const DT: f32 = 1.0 / 60.0;

    struct Side {
        session: NetSession<LoopbackTransport>,
        game: CrateRush,
        entities: Vec<Entity>,
        physics: FunnyPhysicsWorld,
        player: Player,
        yaw: f32,
        pitch: f32,
    }

    impl Side {
        fn new(hub: &LoopbackHub, peer: PeerId, name: &str) -> Self {
            Self {
                session: NetSession::new(hub.endpoint(peer), name),
                game: CrateRush::new(),
                entities: Vec::new(),
                physics: FunnyPhysicsWorld::new(),
                player: Player::new(Vector3::zero()),
                yaw: 0.0,
                pitch: 0.0,
            }
        }

        fn look(&mut self, dir: Vector3<f32>) {
            self.yaw = dir.z.atan2(dir.x);
            self.pitch = dir.y.clamp(-1.0, 1.0).asin();
        }

        fn pump(&mut self) -> SessionOutput {
            let host = self.session.is_host() || self.session.role == Role::Offline;
            if host {
                let mut views = vec![PlayerView { id: 0, eye: self.player.eye(), dir: Vector3::unit_z() }];
                views.extend(self.session.remote_views());
                self.session.push_props(&mut self.physics, &self.game, &self.entities);
                self.physics.step(DT);
                self.game.tick(DT, &views, &mut self.entities, &mut self.physics);
            } else {
                self.physics.step_effects(DT);
            }
            let out = self.session.update(DT, &mut self.game, &mut self.entities, &mut self.physics, &self.player, self.yaw, self.pitch);
            if let Some((feet, _)) = out.teleport {
                self.player.teleport(feet);
            }
            out
        }
    }

    fn host_and_clients(n: usize) -> (LoopbackHub, Side, Vec<Side>) {
        let hub = LoopbackHub::new();
        let mut host = Side::new(&hub, 100, "Host");
        host.game.start_round(&mut host.entities, &mut host.physics, &mut host.player);
        host.session.start_host(&mut host.game, &host.entities);
        let clients = (0..n)
            .map(|i| {
                let mut c = Side::new(&hub, 200 + i as u64, &format!("Client{i}"));
                c.session.connect(100);
                c
            })
            .collect();
        (hub, host, clients)
    }

    fn run(host: &mut Side, clients: &mut [Side], seconds: f32) {
        for _ in 0..(seconds / DT) as usize {
            for c in clients.iter_mut() {
                c.pump();
            }
            host.pump();
        }
    }

    #[test]
    fn clients_join_and_get_the_same_world() {
        let (_hub, mut host, mut clients) = host_and_clients(2);
        run(&mut host, &mut clients, 0.5);

        assert_eq!(host.session.players.len(), 2);
        let ids: Vec<_> = clients.iter().map(|c| c.session.local_id()).collect();
        assert_eq!(ids, vec![Some(1), Some(2)]);
        for c in &clients {
            assert_eq!(c.entities.len(), host.entities.len());
            assert_eq!(c.physics.static_colliders.len(), host.physics.static_colliders.len());
            assert_eq!(c.game.crates_total, host.game.crates_total);
            assert_eq!(c.game.player_names.len(), 3, "roster: {:?}", c.game.player_names);
            // Each client sees the host + the other client.
            assert_eq!(c.session.players.len(), 2);
        }
    }

    #[test]
    fn props_follow_the_host() {
        let (_hub, mut host, mut clients) = host_and_clients(1);
        run(&mut host, &mut clients, 0.3);
        let e = host.entities.iter().position(|e| e.name == "Rush_Crate_01").unwrap();
        let b = host.entities[e].physics_body_index.unwrap();
        host.physics.bodies[b].apply_impulse(Vector3::new(20.0, 10.0, 0.0));
        run(&mut host, &mut clients, 3.0); // long enough for it to come to rest

        let host_pos = host.physics.bodies[b].position;
        let c = &clients[0];
        let ce = c.entities.iter().position(|e| e.name == "Rush_Crate_01").unwrap();
        let client_pos = c.physics.bodies[c.entities[ce].physics_body_index.unwrap()].position;
        assert!((host_pos - client_pos).magnitude() < 0.1, "host {host_pos:?} client {client_pos:?}");
    }

    #[test]
    fn client_throw_is_resolved_by_host_and_credited() {
        let (_hub, mut host, mut clients) = host_and_clients(1);
        run(&mut host, &mut clients, 0.3);

        // Put the client next to a crate and have it grab, then throw it into the pool.
        let e = host.entities.iter().position(|e| e.name == "Rush_Crate_01").unwrap();
        let crate_pos = host.physics.bodies[host.entities[e].physics_body_index.unwrap()].position;
        let c = &mut clients[0];
        c.player.teleport(crate_pos + Vector3::new(0.0, -0.55, 2.5));
        run(&mut host, &mut clients, 0.3); // host learns where the client is

        let c = &mut clients[0];
        let eye = c.player.eye();
        let dir = (crate_pos - eye).normalize();
        c.look(dir);
        run(&mut host, &mut clients, 0.2); // host learns where the client is looking
        let c = &mut clients[0];
        c.session.send_action(ActionKind::Grab, eye, dir, Vector3::zero());
        run(&mut host, &mut clients, 0.5);
        assert!(host.game.held_entity(1).is_some(), "host should see client 1 holding the crate");

        // Throw straight at the tub.
        let c = &mut clients[0];
        let to_pool = (pool_center() + Vector3::new(0.0, 2.0, 0.0) - c.player.eye()).normalize();
        let eye = c.player.eye();
        c.session.send_action(ActionKind::Fire, eye, to_pool, Vector3::zero());
        run(&mut host, &mut clients, 0.05);
        // Teleport the thrown crate into the tub to keep the test about networking, not aim.
        let id = host.entities.iter().find(|en| en.name == "Rush_Crate_01").map(|en| en.id).unwrap();
        assert_eq!(host.game.last_touch.get(&id), Some(&1));
        let b = host.entities.iter().find(|en| en.id == id).unwrap().physics_body_index.unwrap();
        host.physics.bodies[b].position = pool_center();
        run(&mut host, &mut clients, 0.5);

        assert_eq!(host.game.sinks_by_player.get(&1), Some(&1));
        let c = &clients[0];
        assert_eq!(c.game.crates_sunk, 1, "score syncs to the client");
        assert!(!c.entities.iter().any(|e| e.name == "Rush_Crate_01"), "sunk crate removed on client too");
        assert!(c.game.messages.iter().any(|m| m.text.contains("Client0: SPLASH")), "feed: {:?}", c.game.messages);
    }

    #[test]
    fn round_restart_reaches_clients() {
        let (_hub, mut host, mut clients) = host_and_clients(1);
        run(&mut host, &mut clients, 0.3);
        // Sink one crate, then restart: client must get the full crate set back.
        let b = host.entities.iter().find(|e| e.name == "Rush_Crate_02").unwrap().physics_body_index.unwrap();
        host.physics.bodies[b].position = pool_center();
        run(&mut host, &mut clients, 0.3);
        assert_eq!(clients[0].game.crates_sunk, 1);

        clients[0].player.teleport(Vector3::new(20.0, 0.0, -20.0));
        host.game.start_round(&mut host.entities, &mut host.physics, &mut host.player);
        host.session.on_round_started(&host.entities);
        run(&mut host, &mut clients, 0.3);
        let c = &clients[0];
        assert_eq!(c.game.crates_sunk, 0);
        assert_eq!(c.entities.len(), host.entities.len());
        assert!((c.player.feet() - spawn_for(1)).magnitude() < 0.5, "client teleported to its spawn");
    }

    #[test]
    fn survives_packet_loss() {
        let (hub, mut host, mut clients) = host_and_clients(1);
        hub.set_unreliable_loss(Some(3)); // lose every 3rd snapshot / state packet
        run(&mut host, &mut clients, 1.0);
        assert_eq!(clients[0].session.local_id(), Some(1));
        assert_eq!(clients[0].game.crates_total, host.game.crates_total);
    }

    #[test]
    fn host_leaving_drops_clients_and_client_leaving_frees_slot() {
        let (_hub, mut host, mut clients) = host_and_clients(2);
        run(&mut host, &mut clients, 0.3);
        let (game, entities, physics) = (&mut host.game, &host.entities, &mut host.physics);
        host.session.peer_left(200, game, entities, physics);
        assert_eq!(host.session.players.len(), 1);
        assert!(!host.game.player_names.contains_key(&1));

        let c = &mut clients[1];
        let out = c.session.peer_left(100, &mut c.game, &c.entities, &mut c.physics);
        assert!(out.and_then(|o| o.dropped).is_some());
    }

    #[test]
    fn rejects_when_full() {
        let (_hub, mut host, mut clients) = host_and_clients(MAX_PLAYERS);
        run(&mut host, &mut clients, 0.5);
        assert_eq!(host.session.players.len(), MAX_PLAYERS - 1);
        let rejected = clients.iter().filter(|c| c.session.local_id().is_none()).count();
        assert_eq!(rejected, 1);
    }

    #[test]
    fn spoofed_player_id_is_ignored() {
        let (_hub, mut host, mut clients) = host_and_clients(1);
        run(&mut host, &mut clients, 0.3);
        // Client 1 claims to be the host (id 0) - host must file it under id 1.
        let mut evil = PlayerState { id: 0, position: [5.0, 0.9, 5.0], velocity: [0.0; 3], yaw: 0.0, pitch: 0.0, crouched: false };
        evil.id = HOST_PLAYER;
        clients[0].session.transport.send(100, &Message::State(evil).encode(), false);
        host.pump();
        assert_eq!(host.session.players[0].id, 1);
        assert_eq!(host.session.players[0].state.position, [5.0, 0.9, 5.0]);
    }
}
