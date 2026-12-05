//! Wire protocol for Crate Rush co-op. Hand-rolled little-endian binary encoding,
//! no serde: every message is a tag byte followed by its fields.

pub const PROTOCOL_VERSION: u16 = 1;
pub type PlayerId = u8;
pub const HOST_PLAYER: PlayerId = 0;
pub const MAX_PLAYERS: usize = 8;

#[derive(Debug, Clone, PartialEq)]
pub struct NetEntity {
    pub net_id: u16,
    pub name: String,
    pub kind: u8, // EntityType as u8, see network::session::entity_type_{to,from}_u8
    pub position: [f32; 3],
    pub rotation: [f32; 3],
    pub scale: [f32; 3],
    pub color: [f32; 4],
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BodyState {
    pub net_id: u16,
    pub position: [f32; 3],
    pub rotation: [f32; 3],
    /// bit 0 = leaking, bit 1 = held by someone
    pub flags: u8,
    /// 0..=255 maps to 0.0..=1.0
    pub liquid: u8,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlayerState {
    pub id: PlayerId,
    pub position: [f32; 3],
    pub velocity: [f32; 3],
    pub yaw: f32,
    pub pitch: f32,
    pub crouched: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ScoreState {
    pub round_state: u8, // 0 playing, 1 won, 2 time up
    pub time_left: f32,
    pub score: i32,
    pub best_score: i32,
    pub crates_total: u16,
    pub crates_sunk: u16,
    pub sinks_by_player: Vec<(PlayerId, u16)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActionKind {
    Grab,
    Fire,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Message {
    // ---- client -> host ----
    Hello { version: u16, name: String },
    State(PlayerState),
    Action { kind: ActionKind, eye: [f32; 3], dir: [f32; 3], velocity: [f32; 3] },
    RequestRestart,
    // ---- host -> client ----
    Welcome { your_id: PlayerId },
    Rejected { reason: String },
    RoundStart { entities: Vec<NetEntity> },
    Snapshot { tick: u32, score: ScoreState, players: Vec<PlayerState>, bodies: Vec<BodyState> },
    PlayerInfo { id: PlayerId, name: String },
    PlayerLeft { id: PlayerId },
    Feed { text: String, big: bool },
    Splash { position: [f32; 3] },
    /// Host moved this player (round restart).
    Teleport { feet: [f32; 3], yaw: f32 },
}

// ---------------------------------------------------------------------------
// Encoding
// ---------------------------------------------------------------------------

#[derive(Default)]
struct Writer(Vec<u8>);

impl Writer {
    fn u8(&mut self, v: u8) {
        self.0.push(v);
    }
    fn u16(&mut self, v: u16) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    fn u32(&mut self, v: u32) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    fn i32(&mut self, v: i32) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    fn f32(&mut self, v: f32) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    fn bool(&mut self, v: bool) {
        self.u8(v as u8);
    }
    fn vec3(&mut self, v: [f32; 3]) {
        v.iter().for_each(|x| self.f32(*x));
    }
    fn vec4(&mut self, v: [f32; 4]) {
        v.iter().for_each(|x| self.f32(*x));
    }
    fn str(&mut self, s: &str) {
        // At most 255 bytes, cut on a char boundary so the far side gets valid UTF-8.
        let mut cut = s.len().min(255);
        while !s.is_char_boundary(cut) {
            cut -= 1;
        }
        self.u8(cut as u8);
        self.0.extend_from_slice(&s.as_bytes()[..cut]);
    }
    fn player(&mut self, p: &PlayerState) {
        self.u8(p.id);
        self.vec3(p.position);
        self.vec3(p.velocity);
        self.f32(p.yaw);
        self.f32(p.pitch);
        self.bool(p.crouched);
    }
}

struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let end = self.pos.checked_add(n)?;
        let slice = self.data.get(self.pos..end)?;
        self.pos = end;
        Some(slice)
    }
    fn u8(&mut self) -> Option<u8> {
        Some(self.take(1)?[0])
    }
    fn u16(&mut self) -> Option<u16> {
        Some(u16::from_le_bytes(self.take(2)?.try_into().ok()?))
    }
    fn u32(&mut self) -> Option<u32> {
        Some(u32::from_le_bytes(self.take(4)?.try_into().ok()?))
    }
    fn i32(&mut self) -> Option<i32> {
        Some(i32::from_le_bytes(self.take(4)?.try_into().ok()?))
    }
    fn f32(&mut self) -> Option<f32> {
        let v = f32::from_le_bytes(self.take(4)?.try_into().ok()?);
        // Never let NaN/inf from a peer into the simulation.
        v.is_finite().then_some(v)
    }
    fn bool(&mut self) -> Option<bool> {
        Some(self.u8()? != 0)
    }
    fn vec3(&mut self) -> Option<[f32; 3]> {
        Some([self.f32()?, self.f32()?, self.f32()?])
    }
    fn vec4(&mut self) -> Option<[f32; 4]> {
        Some([self.f32()?, self.f32()?, self.f32()?, self.f32()?])
    }
    fn str(&mut self) -> Option<String> {
        let len = self.u8()? as usize;
        String::from_utf8(self.take(len)?.to_vec()).ok()
    }
    fn count(&mut self, max: usize) -> Option<usize> {
        let n = self.u16()? as usize;
        (n <= max).then_some(n)
    }
    fn player(&mut self) -> Option<PlayerState> {
        Some(PlayerState {
            id: self.u8()?,
            position: self.vec3()?,
            velocity: self.vec3()?,
            yaw: self.f32()?,
            pitch: self.f32()?,
            crouched: self.bool()?,
        })
    }
}

const MAX_LIST: usize = 4096;

impl Message {
    pub fn encode(&self) -> Vec<u8> {
        let mut w = Writer::default();
        match self {
            Message::Hello { version, name } => {
                w.u8(1);
                w.u16(*version);
                w.str(name);
            }
            Message::State(p) => {
                w.u8(2);
                w.player(p);
            }
            Message::Action { kind, eye, dir, velocity } => {
                w.u8(3);
                w.u8(match kind {
                    ActionKind::Grab => 0,
                    ActionKind::Fire => 1,
                });
                w.vec3(*eye);
                w.vec3(*dir);
                w.vec3(*velocity);
            }
            Message::RequestRestart => w.u8(4),
            Message::Welcome { your_id } => {
                w.u8(10);
                w.u8(*your_id);
            }
            Message::Rejected { reason } => {
                w.u8(11);
                w.str(reason);
            }
            Message::RoundStart { entities } => {
                w.u8(12);
                w.u16(entities.len() as u16);
                for e in entities {
                    w.u16(e.net_id);
                    w.str(&e.name);
                    w.u8(e.kind);
                    w.vec3(e.position);
                    w.vec3(e.rotation);
                    w.vec3(e.scale);
                    w.vec4(e.color);
                }
            }
            Message::Snapshot { tick, score, players, bodies } => {
                w.u8(13);
                w.u32(*tick);
                w.u8(score.round_state);
                w.f32(score.time_left);
                w.i32(score.score);
                w.i32(score.best_score);
                w.u16(score.crates_total);
                w.u16(score.crates_sunk);
                w.u16(score.sinks_by_player.len() as u16);
                for (id, n) in &score.sinks_by_player {
                    w.u8(*id);
                    w.u16(*n);
                }
                w.u16(players.len() as u16);
                players.iter().for_each(|p| w.player(p));
                w.u16(bodies.len() as u16);
                for b in bodies {
                    w.u16(b.net_id);
                    w.vec3(b.position);
                    w.vec3(b.rotation);
                    w.u8(b.flags);
                    w.u8(b.liquid);
                }
            }
            Message::PlayerInfo { id, name } => {
                w.u8(14);
                w.u8(*id);
                w.str(name);
            }
            Message::PlayerLeft { id } => {
                w.u8(15);
                w.u8(*id);
            }
            Message::Feed { text, big } => {
                w.u8(16);
                w.str(text);
                w.bool(*big);
            }
            Message::Splash { position } => {
                w.u8(17);
                w.vec3(*position);
            }
            Message::Teleport { feet, yaw } => {
                w.u8(18);
                w.vec3(*feet);
                w.f32(*yaw);
            }
        }
        w.0
    }

    /// Returns None for anything malformed, truncated, oversized or non-finite.
    pub fn decode(data: &[u8]) -> Option<Message> {
        let mut r = Reader { data, pos: 0 };
        let msg = match r.u8()? {
            1 => Message::Hello { version: r.u16()?, name: r.str()? },
            2 => Message::State(r.player()?),
            3 => Message::Action {
                kind: match r.u8()? {
                    0 => ActionKind::Grab,
                    1 => ActionKind::Fire,
                    _ => return None,
                },
                eye: r.vec3()?,
                dir: r.vec3()?,
                velocity: r.vec3()?,
            },
            4 => Message::RequestRestart,
            10 => Message::Welcome { your_id: r.u8()? },
            11 => Message::Rejected { reason: r.str()? },
            12 => {
                let n = r.count(MAX_LIST)?;
                let mut entities = Vec::with_capacity(n);
                for _ in 0..n {
                    entities.push(NetEntity {
                        net_id: r.u16()?,
                        name: r.str()?,
                        kind: r.u8()?,
                        position: r.vec3()?,
                        rotation: r.vec3()?,
                        scale: r.vec3()?,
                        color: r.vec4()?,
                    });
                }
                Message::RoundStart { entities }
            }
            13 => {
                let tick = r.u32()?;
                let round_state = r.u8()?;
                let time_left = r.f32()?;
                let score = r.i32()?;
                let best_score = r.i32()?;
                let crates_total = r.u16()?;
                let crates_sunk = r.u16()?;
                let n = r.count(MAX_PLAYERS)?;
                let mut sinks_by_player = Vec::with_capacity(n);
                for _ in 0..n {
                    sinks_by_player.push((r.u8()?, r.u16()?));
                }
                let n = r.count(MAX_PLAYERS)?;
                let mut players = Vec::with_capacity(n);
                for _ in 0..n {
                    players.push(r.player()?);
                }
                let n = r.count(MAX_LIST)?;
                let mut bodies = Vec::with_capacity(n);
                for _ in 0..n {
                    bodies.push(BodyState {
                        net_id: r.u16()?,
                        position: r.vec3()?,
                        rotation: r.vec3()?,
                        flags: r.u8()?,
                        liquid: r.u8()?,
                    });
                }
                Message::Snapshot {
                    tick,
                    score: ScoreState { round_state, time_left, score, best_score, crates_total, crates_sunk, sinks_by_player },
                    players,
                    bodies,
                }
            }
            14 => Message::PlayerInfo { id: r.u8()?, name: r.str()? },
            15 => Message::PlayerLeft { id: r.u8()? },
            16 => Message::Feed { text: r.str()?, big: r.bool()? },
            17 => Message::Splash { position: r.vec3()? },
            18 => Message::Teleport { feet: r.vec3()?, yaw: r.f32()? },
            _ => return None,
        };
        // Trailing garbage means a version mismatch or corruption.
        (r.pos == data.len()).then_some(msg)
    }

    /// Whether this message must arrive (and in order) or can be dropped.
    pub fn reliable(&self) -> bool {
        !matches!(self, Message::State(_) | Message::Snapshot { .. })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn roundtrip(m: Message) {
        let bytes = m.encode();
        assert_eq!(Message::decode(&bytes), Some(m), "bytes {bytes:?}");
    }

    fn player(id: u8) -> PlayerState {
        PlayerState { id, position: [1.0, 2.0, 3.0], velocity: [0.5, 0.0, -0.5], yaw: 1.2, pitch: -0.3, crouched: true }
    }

    #[test]
    fn every_message_roundtrips() {
        roundtrip(Message::Hello { version: PROTOCOL_VERSION, name: "Donovan".into() });
        roundtrip(Message::State(player(3)));
        roundtrip(Message::Action { kind: ActionKind::Fire, eye: [0.0, 1.7, 0.0], dir: [0.0, 0.0, -1.0], velocity: [1.0, 0.0, 0.0] });
        roundtrip(Message::RequestRestart);
        roundtrip(Message::Welcome { your_id: 2 });
        roundtrip(Message::Rejected { reason: "full".into() });
        roundtrip(Message::RoundStart {
            entities: vec![NetEntity {
                net_id: 7,
                name: "Rush_Crate_01".into(),
                kind: 1,
                position: [1.0, 0.55, -2.0],
                rotation: [0.0, 90.0, 0.0],
                scale: [0.55; 3],
                color: [0.8, 0.6, 0.4, 1.0],
            }],
        });
        roundtrip(Message::Snapshot {
            tick: 99,
            score: ScoreState {
                round_state: 0,
                time_left: 120.5,
                score: 300,
                best_score: 900,
                crates_total: 19,
                crates_sunk: 3,
                sinks_by_player: vec![(0, 2), (1, 1)],
            },
            players: vec![player(0), player(1)],
            bodies: vec![BodyState { net_id: 4, position: [1.0, 2.0, 3.0], rotation: [0.0; 3], flags: 1, liquid: 200 }],
        });
        roundtrip(Message::PlayerInfo { id: 1, name: "Bob".into() });
        roundtrip(Message::PlayerLeft { id: 1 });
        roundtrip(Message::Feed { text: "SPLASH x2 +200".into(), big: false });
        roundtrip(Message::Splash { position: [10.0, 1.0, 10.0] });
        roundtrip(Message::Teleport { feet: [0.0, 0.0, 16.0], yaw: -1.57 });
    }

    #[test]
    fn rejects_garbage() {
        assert_eq!(Message::decode(&[]), None);
        assert_eq!(Message::decode(&[250]), None);
        let mut bytes = Message::Welcome { your_id: 1 }.encode();
        bytes.push(0);
        assert_eq!(Message::decode(&bytes), None, "trailing bytes");
        let bytes = Message::State(player(1)).encode();
        assert_eq!(Message::decode(&bytes[..bytes.len() - 1]), None, "truncated");
    }

    #[test]
    fn rejects_nan_from_peers() {
        let mut p = player(1);
        p.position[0] = f32::NAN;
        assert_eq!(Message::decode(&Message::State(p).encode()), None);
    }

    #[test]
    fn rejects_absurd_list_lengths() {
        // Snapshot claiming 60k players must not allocate or parse.
        let mut bytes = vec![13];
        bytes.extend_from_slice(&0u32.to_le_bytes());
        bytes.push(0);
        bytes.extend_from_slice(&1.0f32.to_le_bytes());
        bytes.extend_from_slice(&0i32.to_le_bytes());
        bytes.extend_from_slice(&0i32.to_le_bytes());
        bytes.extend_from_slice(&0u16.to_le_bytes());
        bytes.extend_from_slice(&0u16.to_le_bytes());
        bytes.extend_from_slice(&60000u16.to_le_bytes());
        assert_eq!(Message::decode(&bytes), None);
    }

    #[test]
    fn long_and_unicode_names_stay_valid() {
        let name = "é".repeat(200); // 400 bytes
        let bytes = Message::PlayerInfo { id: 1, name }.encode();
        match Message::decode(&bytes) {
            Some(Message::PlayerInfo { name, .. }) => assert!(name.len() <= 255 && name.chars().all(|c| c == 'é')),
            other => panic!("{other:?}"),
        }
    }
}
