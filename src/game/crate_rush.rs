//! CRATE RUSH - get every crate into the water tub before the clock runs out.
//!
//! Tools: the Grabber (E to pick up / drop, Left Mouse to throw) and a punt
//! (Left Mouse with empty hands). Crates that land inside the tub sink and score.
//! Sinking several in quick succession builds a combo. Dunking the test dummy is
//! worth a one-off bonus, because of course it is.

use crate::game::player::Player;
use crate::map::{build_gm_construct_playground, point_in_pool, rebuild_physics_from_entities, POOL_CENTER};
use crate::model::{Entity, EntityType};
use crate::network::protocol::{PlayerId, HOST_PLAYER};
use crate::physics::FunnyPhysicsWorld;
use cgmath::*;
use std::collections::HashMap;

pub const ROUND_SECONDS: f32 = 150.0;
pub const GRAB_RANGE: f32 = 4.0;
pub const PUNT_RANGE: f32 = 6.0;
const HOLD_DISTANCE: f32 = 1.9;
const THROW_SPEED: f32 = 17.0;
const PUNT_SPEED: f32 = 9.0;
const COMBO_WINDOW: f32 = 4.0;
const SINK_POINTS: i32 = 100;
const DUNK_BONUS: i32 = 250;
const TIME_BONUS_PER_SECOND: i32 = 20;
const MAX_GRAB_MASS: f32 = 5.0;

pub const SPAWN_FEET: [f32; 3] = [0.0, 0.0, 16.0];
pub const SPAWN_YAW_DEG: f32 = -90.0;

/// Extra crates scattered around the map for the round (feet on the ground or a roof).
const EXTRA_CRATES: [[f32; 3]; 12] = [
    [-6.0, 0.55, -6.0],
    [2.5, 0.55, 7.5],
    [-12.0, 0.55, 12.0],
    [0.0, 0.55, -20.0],
    [18.0, 0.55, -12.0],
    [-20.0, 0.55, -16.0],
    [-16.0, 8.55, -5.0], // on the white building roof - take the stairs
    [-16.0, 8.55, 5.0],
    [0.0, 1.75, -14.0], // on the ramp
    [22.0, 0.55, 22.0],
    [-24.0, 0.55, 24.0],
    [14.0, 0.55, -20.0],
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RoundState {
    Playing,
    Won,
    TimeUp,
}

/// Something the host should tell everyone about.
#[derive(Debug, Clone, PartialEq)]
pub enum GameEvent {
    Feed { text: String, big: bool },
    Splash { position: Vector3<f32> },
}

/// Where a player is looking this tick (used to carry held objects).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlayerView {
    pub id: PlayerId,
    pub eye: Vector3<f32>,
    pub dir: Vector3<f32>,
}

#[derive(Debug, Clone)]
pub struct HudMessage {
    pub text: String,
    pub age: f32,
    pub big: bool,
}

#[derive(Debug, Clone)]
pub struct CrateRush {
    pub state: RoundState,
    pub time_left: f32,
    pub score: i32,
    pub best_score: i32,
    pub combo: i32,
    pub crates_total: usize,
    pub crates_sunk: usize,
    pub dummy_dunked: bool,
    pub messages: Vec<HudMessage>,
    /// Player -> entity id of whatever their Grabber is holding.
    pub holds: HashMap<PlayerId, u64>,
    /// Entity id -> last player who grabbed / threw / punted it (gets the credit).
    pub last_touch: HashMap<u64, PlayerId>,
    pub sinks_by_player: HashMap<PlayerId, u16>,
    pub player_names: HashMap<PlayerId, String>,
    /// Drained by the network session (host) to broadcast.
    pub events: Vec<GameEvent>,
    elapsed: f32,
    last_sink_time: f32,
}

impl Default for CrateRush {
    fn default() -> Self {
        Self::new()
    }
}

impl CrateRush {
    pub fn new() -> Self {
        Self {
            state: RoundState::Playing,
            time_left: ROUND_SECONDS,
            score: 0,
            best_score: 0,
            combo: 0,
            crates_total: 0,
            crates_sunk: 0,
            dummy_dunked: false,
            messages: Vec::new(),
            holds: HashMap::new(),
            last_touch: HashMap::new(),
            sinks_by_player: HashMap::new(),
            player_names: HashMap::new(),
            events: Vec::new(),
            elapsed: 0.0,
            last_sink_time: f32::NEG_INFINITY,
        }
    }

    /// Fade out feed lines. Called by `tick`; clients call it directly.
    pub fn age_messages(&mut self, dt: f32) {
        for m in &mut self.messages {
            m.age += dt;
        }
        self.messages.retain(|m| m.age < if m.big { 4.0 } else { 2.5 });
    }

    pub fn crates_left(&self) -> usize {
        self.crates_total.saturating_sub(self.crates_sunk)
    }

    /// Show a feed line locally (clients use this for lines received from the host).
    pub fn show_message(&mut self, text: impl Into<String>, big: bool) {
        self.messages.push(HudMessage { text: text.into(), age: 0.0, big });
        if self.messages.len() > 5 {
            self.messages.remove(0);
        }
    }

    fn say(&mut self, text: impl Into<String>, big: bool) {
        let text = text.into();
        self.events.push(GameEvent::Feed { text: text.clone(), big });
        self.show_message(text, big);
    }

    fn name_of(&self, id: PlayerId) -> Option<&str> {
        // Only name people when there's more than one of them.
        (self.player_names.len() > 1)
            .then(|| self.player_names.get(&id).map(String::as_str))
            .flatten()
    }

    pub fn held_entity(&self, player: PlayerId) -> Option<u64> {
        self.holds.get(&player).copied()
    }

    /// Release whatever a player was holding (e.g. they left the game).
    pub fn release(&mut self, player: PlayerId, entities: &[Entity], physics: &mut FunnyPhysicsWorld) {
        if let Some(b) = self.held_body(player, entities) {
            physics.bodies[b].held = false;
        }
        self.holds.remove(&player);
    }

    /// Rebuild the map, scatter crates, reset the player and the clock.
    pub fn start_round(&mut self, entities: &mut Vec<Entity>, physics: &mut FunnyPhysicsWorld, player: &mut Player) {
        build_gm_construct_playground(entities, physics);
        for (i, p) in EXTRA_CRATES.iter().enumerate() {
            entities.push(Entity::new_with_type(
                &format!("Rush_Crate_{:02}", i + 1),
                Vector3::new(p[0], p[1], p[2]),
                Vector3::new(0.55, 0.55, 0.55),
                [0.80, 0.58, 0.36, 1.0],
                EntityType::DestructibleCrate,
            ));
        }
        rebuild_physics_from_entities(entities, physics);
        physics.particles.droplets.clear();

        let best = self.best_score.max(self.score);
        let names = std::mem::take(&mut self.player_names);
        *self = Self::new();
        self.best_score = best;
        self.player_names = names;
        self.crates_total = entities
            .iter()
            .filter(|e| e.entity_type == EntityType::DestructibleCrate)
            .count();
        player.teleport(Vector3::from(SPAWN_FEET));
        player.ignore_body = None;
        self.say("CRATE RUSH - dunk every crate in the tub!", true);
    }

    pub fn held_body(&self, player: PlayerId, entities: &[Entity]) -> Option<usize> {
        let id = self.held_entity(player)?;
        entities.iter().find(|e| e.id == id)?.physics_body_index
    }

    /// Body the player is aiming at within `range`, if it can be manipulated.
    pub fn aim_target(
        &self,
        player: PlayerId,
        eye: Vector3<f32>,
        dir: Vector3<f32>,
        range: f32,
        entities: &[Entity],
        physics: &FunnyPhysicsWorld,
    ) -> Option<usize> {
        let ignore = self.held_body(player, entities);
        physics.raycast(eye, dir, range, ignore)?.body
    }

    /// E key: pick up what we're looking at, or drop what we're holding.
    pub fn toggle_grab(
        &mut self,
        player: PlayerId,
        eye: Vector3<f32>,
        dir: Vector3<f32>,
        entities: &[Entity],
        physics: &mut FunnyPhysicsWorld,
    ) {
        if let Some(b) = self.held_body(player, entities) {
            physics.bodies[b].held = false;
            self.holds.remove(&player);
            return;
        }
        if let Some(b) = self.aim_target(player, eye, dir, GRAB_RANGE, entities, physics) {
            let body = &mut physics.bodies[b];
            if body.mass > MAX_GRAB_MASS || body.held {
                return; // too heavy, or someone else already has it
            }
            body.held = true;
            body.wake();
            if let Some(id) = body.entity_id {
                self.holds.insert(player, id);
                self.last_touch.insert(id, player);
            }
        }
    }

    /// Left mouse: throw the held object, or punt whatever is in front of us.
    pub fn primary_fire(
        &mut self,
        player: PlayerId,
        eye: Vector3<f32>,
        dir: Vector3<f32>,
        player_velocity: Vector3<f32>,
        entities: &[Entity],
        physics: &mut FunnyPhysicsWorld,
    ) {
        if let Some(b) = self.held_body(player, entities) {
            let body = &mut physics.bodies[b];
            body.held = false;
            body.velocity = dir * THROW_SPEED + player_velocity * 0.5;
            body.angular_velocity += Vector3::new(dir.z, 0.3, -dir.x) * 4.0;
            if body.is_water_bottle {
                body.is_leaking = true;
            }
            self.holds.remove(&player);
            return;
        }
        if let Some(b) = self.aim_target(player, eye, dir, PUNT_RANGE, entities, physics) {
            let body = &mut physics.bodies[b];
            if let Some(id) = body.entity_id {
                self.last_touch.insert(id, player);
            }
            let push = (dir + Vector3::new(0.0, 0.35, 0.0)).normalize() * PUNT_SPEED;
            body.apply_impulse(push * body.mass);
            if body.is_water_bottle {
                body.is_leaking = true;
            }
        }
    }

    /// Fixed-rate game logic (host / single player only). `views` says where each
    /// player is looking, so held objects follow them. Returns true if entities were
    /// removed (body indices are invalid after that).
    pub fn tick(
        &mut self,
        dt: f32,
        views: &[PlayerView],
        entities: &mut Vec<Entity>,
        physics: &mut FunnyPhysicsWorld,
    ) -> bool {
        self.elapsed += dt;
        self.age_messages(dt);

        // --- Carry held objects in front of whoever holds them ---------------
        let holders: Vec<PlayerId> = self.holds.keys().copied().collect();
        for pid in holders {
            let (Some(view), Some(b)) = (views.iter().find(|v| v.id == pid), self.held_body(pid, entities)) else {
                self.holds.remove(&pid);
                continue;
            };
            let target = view.eye + view.dir * HOLD_DISTANCE;
            let body = &mut physics.bodies[b];
            let error = target - body.position;
            // Generous: a grab can start GRAB_RANGE away, and over the network the
            // holder's view direction arrives a little late.
            if error.magnitude() > GRAB_RANGE + 0.5 {
                // Snagged on a wall or yanked away: let go.
                body.held = false;
                self.holds.remove(&pid);
            } else {
                let mut v = error * 14.0;
                if v.magnitude() > 25.0 {
                    v = v.normalize() * 25.0;
                }
                body.velocity = v;
                body.held = true; // re-assert: a physics rebuild resets this flag
                body.angular_velocity *= 0.9;
                body.wake();
            }
        }

        if self.state != RoundState::Playing {
            return false;
        }

        self.time_left = (self.time_left - dt).max(0.0);

        // --- Sinking -----------------------------------------------------------
        let sunk: Vec<usize> = entities
            .iter()
            .enumerate()
            .filter(|(_, e)| e.entity_type == EntityType::DestructibleCrate)
            .filter(|(_, e)| !self.holds.values().any(|h| *h == e.id))
            .filter_map(|(i, e)| {
                let b = e.physics_body_index?;
                point_in_pool(physics.bodies.get(b)?.position).then_some(i)
            })
            .collect();

        for &i in &sunk {
            if self.elapsed - self.last_sink_time <= COMBO_WINDOW {
                self.combo += 1;
            } else {
                self.combo = 1;
            }
            self.last_sink_time = self.elapsed;
            let points = SINK_POINTS * self.combo;
            self.score += points;
            self.crates_sunk += 1;
            let splash_at = entities[i].position + Vector3::new(0.0, 0.6, 0.0);
            physics
                .particles
                .spawn_burst(splash_at, 16, [0.2, 0.65, 1.0, 0.75], 0.1, 4.0);
            self.events.push(GameEvent::Splash { position: splash_at });
            let who = self.last_touch.get(&entities[i].id).copied().unwrap_or(HOST_PLAYER);
            *self.sinks_by_player.entry(who).or_default() += 1;
            let prefix = self.name_of(who).map(|n| format!("{n}: ")).unwrap_or_default();
            if self.combo > 1 {
                self.say(format!("{prefix}SPLASH x{}  +{}", self.combo, points), false);
            } else {
                self.say(format!("{prefix}SPLASH  +{points}"), false);
            }
        }
        let removed = !sunk.is_empty();
        if removed {
            for &i in sunk.iter().rev() {
                entities.remove(i);
            }
            rebuild_physics_from_entities(entities, physics);
        }

        // --- Dummy dunk bonus ----------------------------------------------------
        if !self.dummy_dunked {
            let dunked = entities.iter().any(|e| {
                e.entity_type == EntityType::RagdollBone
                    && e.name.ends_with("_Torso")
                    && e.physics_body_index
                        .and_then(|b| physics.bodies.get(b))
                        .is_some_and(|b| point_in_pool(b.position))
            });
            if dunked {
                self.dummy_dunked = true;
                self.score += DUNK_BONUS;
                self.say(format!("DUMMY DUNKED!  +{DUNK_BONUS}"), true);
            }
        }

        // --- Round end -------------------------------------------------------------
        if self.crates_total > 0 && self.crates_left() == 0 {
            let bonus = self.time_left.floor() as i32 * TIME_BONUS_PER_SECOND;
            self.score += bonus;
            self.state = RoundState::Won;
            self.best_score = self.best_score.max(self.score);
            self.say(format!("ALL CRATES DUNKED!  time bonus +{bonus}"), true);
        } else if self.time_left <= 0.0 {
            self.state = RoundState::TimeUp;
            self.best_score = self.best_score.max(self.score);
            self.say("TIME!", true);
        }
        removed
    }

    // ---------------------------------------------------------------------------
    // HUD
    // ---------------------------------------------------------------------------

    pub fn draw_hud(&self, ctx: &egui::Context, player: &Player, aim_hint: Option<&str>, paused: bool, net: &NetHud) {
        use egui::{Align2, Color32, FontId, Pos2, Stroke};
        let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::new("crate_rush_hud")));
        let screen = ctx.screen_rect();
        let c = screen.center();
        let white = Color32::from_rgb(245, 245, 245);
        let shadow = Color32::from_black_alpha(160);
        let accent = Color32::from_rgb(255, 196, 64);

        let text = |pos: Pos2, align: Align2, s: &str, size: f32, color: Color32| {
            painter.text(pos + egui::vec2(2.0, 2.0), align, s, FontId::proportional(size), shadow);
            painter.text(pos, align, s, FontId::proportional(size), color);
        };

        // Crosshair
        let gap = 4.0;
        let len = 8.0;
        let stroke = Stroke::new(2.0_f32, if aim_hint.is_some() { accent } else { white });
        for (dx, dy) in [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] {
            let a = c + egui::vec2(dx * gap, dy * gap);
            let b = c + egui::vec2(dx * (gap + len), dy * (gap + len));
            painter.line_segment([a, b], stroke);
        }
        if let Some(hint) = aim_hint {
            text(c + egui::vec2(0.0, 28.0), Align2::CENTER_TOP, hint, 16.0, accent);
        }

        // Top bar: timer, score, crates
        let secs = self.time_left.ceil() as i32;
        let timer_color = if self.time_left < 15.0 && self.state == RoundState::Playing {
            Color32::from_rgb(255, 90, 80)
        } else {
            white
        };
        text(Pos2::new(c.x, screen.top() + 16.0), Align2::CENTER_TOP, &format!("{}:{:02}", secs / 60, secs % 60), 34.0, timer_color);
        text(
            Pos2::new(screen.left() + 20.0, screen.top() + 16.0),
            Align2::LEFT_TOP,
            &format!("SCORE  {}", self.score),
            26.0,
            white,
        );
        text(
            Pos2::new(screen.left() + 20.0, screen.top() + 48.0),
            Align2::LEFT_TOP,
            &format!("BEST   {}", self.best_score),
            16.0,
            Color32::from_gray(200),
        );
        text(
            Pos2::new(screen.right() - 20.0, screen.top() + 16.0),
            Align2::RIGHT_TOP,
            &format!("CRATES LEFT  {}/{}", self.crates_left(), self.crates_total),
            26.0,
            white,
        );

        // Speedometer (bottom centre) - bhop bragging rights
        let speed = player.horizontal_speed();
        let speed_color = if speed > player.settings.run_speed + 0.5 { accent } else { white };
        text(Pos2::new(c.x, screen.bottom() - 24.0), Align2::CENTER_BOTTOM, &format!("{speed:.1} m/s"), 22.0, speed_color);

        // Feed messages (top centre, under the timer)
        for (i, m) in self.messages.iter().rev().enumerate() {
            let fade = (1.0 - (m.age - 1.5).max(0.0) / 1.5).clamp(0.0, 1.0);
            let col = Color32::from_rgba_unmultiplied(255, 230, 140, (fade * 255.0) as u8);
            let size = if m.big { 28.0 } else { 20.0 };
            text(Pos2::new(c.x, screen.top() + 70.0 + i as f32 * 30.0), Align2::CENTER_TOP, &m.text, size, col);
        }

        // Multiplayer: name tags, scoreboard, connection status
        for (pos, name) in &net.name_tags {
            text(*pos, Align2::CENTER_BOTTOM, name, 15.0, Color32::from_rgb(200, 235, 255));
        }
        if self.player_names.len() > 1 {
            let mut rows: Vec<(String, u16)> = self
                .player_names
                .iter()
                .map(|(id, n)| (n.clone(), self.sinks_by_player.get(id).copied().unwrap_or(0)))
                .collect();
            rows.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
            for (i, (name, sinks)) in rows.iter().enumerate() {
                text(
                    Pos2::new(screen.right() - 20.0, screen.top() + 52.0 + i as f32 * 20.0),
                    Align2::RIGHT_TOP,
                    &format!("{name}  {sinks}"),
                    15.0,
                    Color32::from_gray(225),
                );
            }
        }
        if let Some(status) = &net.status {
            text(Pos2::new(screen.right() - 20.0, screen.bottom() - 20.0), Align2::RIGHT_BOTTOM, status, 14.0, Color32::from_rgb(160, 220, 160));
        }

        // Help line
        text(
            Pos2::new(screen.left() + 20.0, screen.bottom() - 20.0),
            Align2::LEFT_BOTTOM,
            "WASD move  SPACE jump (hold to hop)  CTRL crouch  E grab  LMB throw/punt  R restart  H host  I invite  L leave  F1 editor  ESC pause",
            13.0,
            Color32::from_gray(210),
        );

        // Round over / pause overlays
        let banner = match (self.state, paused) {
            (_, true) => Some(("PAUSED".to_string(), "Click to resume  -  F1 for the editor".to_string())),
            (RoundState::Won, _) => Some((
                format!("YOU WIN!  {} pts", self.score),
                "Press R to play again".to_string(),
            )),
            (RoundState::TimeUp, _) => Some((
                format!("TIME UP  -  {} pts", self.score),
                format!("{} crate(s) left dry.  Press R to try again", self.crates_left()),
            )),
            _ => None,
        };
        if let Some((title, sub)) = banner {
            painter.rect_filled(screen, 0.0, Color32::from_black_alpha(110));
            text(c - egui::vec2(0.0, 30.0), Align2::CENTER_CENTER, &title, 48.0, accent);
            text(c + egui::vec2(0.0, 24.0), Align2::CENTER_CENTER, &sub, 20.0, white);
        }
    }
}

/// Extra HUD info from the network layer.
#[derive(Debug, Clone, Default)]
pub struct NetHud {
    /// Screen positions (egui points) + names to draw above other players.
    pub name_tags: Vec<(egui::Pos2, String)>,
    /// e.g. "Hosting - 3 players" / "Connected to Bob".
    pub status: Option<String>,
}

/// Spawn view yaw (radians) for the camera.
pub fn spawn_yaw() -> Rad<f32> {
    Deg(SPAWN_YAW_DEG).into()
}

/// Where the tub is, for anything that wants to point at it.
pub fn pool_center() -> Vector3<f32> {
    Vector3::new(POOL_CENTER[0], 1.0, POOL_CENTER[1])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup() -> (CrateRush, Vec<Entity>, FunnyPhysicsWorld, Player) {
        let mut game = CrateRush::new();
        let mut entities = Vec::new();
        let mut physics = FunnyPhysicsWorld::new();
        let mut player = Player::new(Vector3::zero());
        game.start_round(&mut entities, &mut physics, &mut player);
        (game, entities, physics, player)
    }

    fn first_crate(entities: &[Entity]) -> usize {
        entities.iter().position(|e| e.entity_type == EntityType::DestructibleCrate).unwrap()
    }

    #[test]
    fn no_crate_starts_in_the_pool() {
        let (game, entities, physics, _) = setup();
        for e in entities.iter().filter(|e| e.entity_type == EntityType::DestructibleCrate) {
            let b = e.physics_body_index.unwrap();
            assert!(!point_in_pool(physics.bodies[b].position), "{} spawns already sunk", e.name);
        }
        assert_eq!(game.crates_sunk, 0);
    }

    #[test]
    fn round_counts_all_crates() {
        let (game, entities, _, _) = setup();
        let crates = entities.iter().filter(|e| e.entity_type == EntityType::DestructibleCrate).count();
        assert_eq!(game.crates_total, crates);
        assert_eq!(crates, 7 + EXTRA_CRATES.len());
    }

    #[test]
    fn crate_dropped_in_pool_scores_and_disappears() {
        let (mut game, mut entities, mut physics, _player) = setup();
        let e = first_crate(&entities);
        let b = entities[e].physics_body_index.unwrap();
        physics.bodies[b].position = pool_center() + Vector3::new(0.0, 2.0, 0.0);
        let before = entities.len();
        for _ in 0..120 {
            physics.step(1.0 / 60.0);
            for i in 0..entities.len() {
                if let Some(b) = entities[i].physics_body_index {
                    entities[i].position = physics.bodies[b].position;
                }
            }
            game.tick(1.0 / 60.0, &[], &mut entities, &mut physics);
        }
        assert_eq!(game.crates_sunk, 1);
        assert_eq!(game.score, SINK_POINTS);
        assert_eq!(entities.len(), before - 1);
    }

    #[test]
    fn quick_sinks_build_a_combo() {
        let (mut game, mut entities, mut physics, _player) = setup();
        let crates: Vec<usize> = entities
            .iter()
            .filter(|e| e.entity_type == EntityType::DestructibleCrate)
            .take(2)
            .map(|e| e.physics_body_index.unwrap())
            .collect();
        for b in crates {
            physics.bodies[b].position = pool_center();
        }
        game.tick(0.01, &[], &mut entities, &mut physics);
        assert_eq!(game.score, SINK_POINTS + SINK_POINTS * 2);
    }

    #[test]
    fn timer_runs_out() {
        let (mut game, mut entities, mut physics, _player) = setup();
        for _ in 0..((ROUND_SECONDS + 1.0) * 10.0) as usize {
            game.tick(0.1, &[], &mut entities, &mut physics);
        }
        assert_eq!(game.state, RoundState::TimeUp);
        assert_eq!(game.time_left, 0.0);
    }

    #[test]
    fn grab_then_throw() {
        let (mut game, mut entities, mut physics, _player) = setup();
        let e = first_crate(&entities);
        let b = entities[e].physics_body_index.unwrap();
        let crate_pos = physics.bodies[b].position;
        let eye = crate_pos + Vector3::new(0.0, 0.0, 3.0);
        let dir = Vector3::new(0.0, 0.0, -1.0);

        game.toggle_grab(0, eye, dir, &entities, &mut physics);
        assert_eq!(game.held_entity(0), Some(entities[e].id));
        for _ in 0..30 {
            game.tick(1.0 / 60.0, &[PlayerView { id: 0, eye, dir }], &mut entities, &mut physics);
            physics.step(1.0 / 60.0);
        }
        let held_at = physics.bodies[b].position;
        assert!((held_at - (eye + dir * HOLD_DISTANCE)).magnitude() < 0.5, "held crate should float in front of us");

        game.primary_fire(0, eye, dir, Vector3::zero(), &entities, &mut physics);
        assert!(game.held_entity(0).is_none());
        assert!(physics.bodies[b].velocity.z < -THROW_SPEED * 0.9);
        assert!(!physics.bodies[b].held);
    }

    #[test]
    fn sink_is_credited_to_whoever_threw_it() {
        let (mut game, mut entities, mut physics, _player) = setup();
        game.player_names.insert(0, "Host".into());
        game.player_names.insert(3, "Bob".into());
        let e = first_crate(&entities);
        let b = entities[e].physics_body_index.unwrap();
        let pos = physics.bodies[b].position;
        let eye = pos + Vector3::new(0.0, 0.0, 3.0);
        game.primary_fire(3, eye, Vector3::new(0.0, 0.0, -1.0), Vector3::zero(), &entities, &mut physics);
        physics.bodies[b].position = pool_center();
        game.tick(0.01, &[], &mut entities, &mut physics);
        assert_eq!(game.sinks_by_player.get(&3), Some(&1));
        assert!(game.messages.iter().any(|m| m.text.starts_with("Bob: SPLASH")));
        assert!(game.events.iter().any(|e| matches!(e, GameEvent::Splash { .. })));
    }

    #[test]
    fn two_players_cannot_hold_the_same_crate() {
        let (mut game, entities, mut physics, _player) = setup();
        let e = first_crate(&entities);
        let pos = physics.bodies[entities[e].physics_body_index.unwrap()].position;
        let eye = pos + Vector3::new(0.0, 0.0, 3.0);
        let dir = Vector3::new(0.0, 0.0, -1.0);
        game.toggle_grab(0, eye, dir, &entities, &mut physics);
        game.toggle_grab(1, eye, dir, &entities, &mut physics);
        assert!(game.held_entity(0).is_some());
        assert!(game.held_entity(1).is_none());
    }

    #[test]
    fn winning_awards_time_bonus() {
        let (mut game, mut entities, mut physics, _player) = setup();
        let bodies: Vec<usize> = entities
            .iter()
            .filter(|e| e.entity_type == EntityType::DestructibleCrate)
            .map(|e| e.physics_body_index.unwrap())
            .collect();
        for b in bodies {
            physics.bodies[b].position = pool_center();
        }
        game.tick(0.01, &[], &mut entities, &mut physics);
        assert_eq!(game.state, RoundState::Won);
        assert!(game.score > SINK_POINTS * game.crates_total as i32);
    }
}
