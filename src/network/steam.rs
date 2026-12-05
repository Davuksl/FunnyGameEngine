//! Steamworks integration: lobbies (host / invite / join) and a `Transport` over
//! ISteamNetworkingMessages (P2P, NAT punch-through and relay handled by Steam).
//!
//! Uses app id 480 (Valve's public "Spacewar" test app) until the project has its
//! own Steam app id - change `STEAM_APP_ID` then.

use crate::network::transport::{PeerId, Transport};
use std::sync::{Arc, Mutex};
use steamworks::{
    CallbackHandle, ChatMemberStateChange, Client, GameLobbyJoinRequested, GameRichPresenceJoinRequested,
    LobbyChatUpdate, LobbyId, LobbyType, SteamId,
};
use steamworks::networking_types::{NetworkingIdentity, SendFlags};

pub const STEAM_APP_ID: u32 = 480;
const CHANNEL: u32 = 0;
const MAX_LOBBY_SIZE: u32 = 8;
const LOBBY_TAG_KEY: &str = "game";
const LOBBY_TAG_VALUE: &str = "funny_game_engine_crate_rush";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SteamEvent {
    /// Our lobby is up; we're the host.
    Hosting { lobby: u64 },
    /// We joined someone's lobby; connect to its owner.
    Joined { lobby: u64, host: PeerId },
    /// Someone left / dropped from our lobby.
    MemberLeft { peer: PeerId },
    MemberJoined { peer: PeerId, name: String },
    Error(String),
}

pub struct SteamNet {
    client: Client,
    lobby: Arc<Mutex<Option<LobbyId>>>,
    events: Arc<Mutex<Vec<SteamEvent>>>,
    _callbacks: Vec<CallbackHandle>,
}

impl SteamNet {
    /// Fails if Steam isn't running (the game then stays offline).
    pub fn init() -> Result<Self, String> {
        let client = Client::init_app(STEAM_APP_ID).map_err(|e| format!("Steam unavailable: {e}"))?;
        let lobby: Arc<Mutex<Option<LobbyId>>> = Arc::new(Mutex::new(None));
        let events: Arc<Mutex<Vec<SteamEvent>>> = Arc::new(Mutex::new(Vec::new()));
        let mut callbacks = Vec::new();

        // Only accept P2P sessions from people in our current lobby.
        {
            let client2 = client.clone();
            let lobby = lobby.clone();
            client.networking_messages().session_request_callback(move |request| {
                let allowed = match (*lobby.lock().unwrap(), request.remote().steam_id()) {
                    (Some(l), Some(who)) => client2.matchmaking().lobby_members(l).contains(&who),
                    _ => false,
                };
                if allowed {
                    request.accept();
                } else {
                    request.reject();
                }
            });
        }

        // Accepted an invite / clicked "Join Game" while already running.
        {
            let (client2, lobby2, ev) = (client.clone(), lobby.clone(), events.clone());
            callbacks.push(client.register_callback(move |req: GameLobbyJoinRequested| {
                join_lobby_inner(&client2, &lobby2, &ev, req.lobby_steam_id);
            }));
        }
        {
            let (client2, lobby2, ev) = (client.clone(), lobby.clone(), events.clone());
            callbacks.push(client.register_callback(move |req: GameRichPresenceJoinRequested| {
                if let Some(id) = parse_connect_lobby(&req.connect) {
                    join_lobby_inner(&client2, &lobby2, &ev, LobbyId::from_raw(id));
                }
            }));
        }
        // People coming and going.
        {
            let (client2, lobby2, ev) = (client.clone(), lobby.clone(), events.clone());
            callbacks.push(client.register_callback(move |u: LobbyChatUpdate| {
                if Some(u.lobby) != *lobby2.lock().unwrap() {
                    return;
                }
                let peer = u.user_changed.raw();
                let event = match u.member_state_change {
                    ChatMemberStateChange::Entered => {
                        SteamEvent::MemberJoined { peer, name: client2.friends().get_friend(u.user_changed).name() }
                    }
                    _ => SteamEvent::MemberLeft { peer },
                };
                ev.lock().unwrap().push(event);
            }));
        }

        Ok(Self { client, lobby, events, _callbacks: callbacks })
    }

    pub fn my_id(&self) -> PeerId {
        self.client.user().steam_id().raw()
    }

    pub fn my_name(&self) -> String {
        self.client.friends().name()
    }

    pub fn in_lobby(&self) -> bool {
        self.lobby.lock().unwrap().is_some()
    }

    /// Call once per frame.
    pub fn run_callbacks(&self) -> Vec<SteamEvent> {
        self.client.run_callbacks();
        std::mem::take(&mut *self.events.lock().unwrap())
    }

    pub fn transport(&self) -> SteamTransport {
        SteamTransport { client: self.client.clone() }
    }

    pub fn host_lobby(&self) {
        let (client2, lobby2, ev) = (self.client.clone(), self.lobby.clone(), self.events.clone());
        self.leave_lobby();
        self.client.matchmaking().create_lobby(LobbyType::FriendsOnly, MAX_LOBBY_SIZE, move |result| match result {
            Ok(id) => {
                *lobby2.lock().unwrap() = Some(id);
                let mm = client2.matchmaking();
                mm.set_lobby_data(id, LOBBY_TAG_KEY, LOBBY_TAG_VALUE);
                mm.set_lobby_joinable(id, true);
                // Lets friends use "Join Game" from your Steam profile.
                client2.friends().set_rich_presence("connect", Some(&format!("+connect_lobby {}", id.raw())));
                client2.friends().set_rich_presence("status", Some("Hosting Crate Rush"));
                ev.lock().unwrap().push(SteamEvent::Hosting { lobby: id.raw() });
            }
            Err(e) => ev.lock().unwrap().push(SteamEvent::Error(format!("Couldn't create lobby: {e}"))),
        });
    }

    pub fn join_lobby(&self, lobby: u64) {
        join_lobby_inner(&self.client, &self.lobby, &self.events, LobbyId::from_raw(lobby));
    }

    /// Opens the Steam overlay's "invite friends" dialog for our lobby.
    pub fn open_invite_dialog(&self) {
        if let Some(l) = *self.lobby.lock().unwrap() {
            self.client.friends().activate_invite_dialog(l);
        }
    }

    pub fn leave_lobby(&self) {
        if let Some(l) = self.lobby.lock().unwrap().take() {
            self.client.matchmaking().leave_lobby(l);
        }
        self.client.friends().set_rich_presence("connect", None);
        self.client.friends().set_rich_presence("status", None);
    }

    pub fn friend_name(&self, peer: PeerId) -> String {
        self.client.friends().get_friend(SteamId::from_raw(peer)).name()
    }
}

fn join_lobby_inner(
    client: &Client,
    lobby: &Arc<Mutex<Option<LobbyId>>>,
    events: &Arc<Mutex<Vec<SteamEvent>>>,
    target: LobbyId,
) {
    if let Some(old) = lobby.lock().unwrap().take() {
        client.matchmaking().leave_lobby(old);
    }
    let (client2, lobby2, ev) = (client.clone(), lobby.clone(), events.clone());
    client.matchmaking().join_lobby(target, move |result| match result {
        Ok(id) => {
            *lobby2.lock().unwrap() = Some(id);
            let host = client2.matchmaking().lobby_owner(id).raw();
            if host == client2.user().steam_id().raw() {
                ev.lock().unwrap().push(SteamEvent::Error("That's your own lobby".into()));
            } else {
                client2.friends().set_rich_presence("status", Some("Playing Crate Rush"));
                ev.lock().unwrap().push(SteamEvent::Joined { lobby: id.raw(), host });
            }
        }
        Err(()) => ev.lock().unwrap().push(SteamEvent::Error("Couldn't join that lobby (full or closed)".into())),
    });
}

/// Parses "+connect_lobby <id>" (from rich presence or the command line).
pub fn parse_connect_lobby(s: &str) -> Option<u64> {
    let mut parts = s.split_whitespace();
    while let Some(p) = parts.next() {
        if p == "+connect_lobby" {
            return parts.next()?.parse().ok();
        }
    }
    None
}

pub struct SteamTransport {
    client: Client,
}

impl Transport for SteamTransport {
    fn local_id(&self) -> PeerId {
        self.client.user().steam_id().raw()
    }

    fn send(&mut self, to: PeerId, data: &[u8], reliable: bool) {
        let flags = if reliable {
            SendFlags::RELIABLE | SendFlags::AUTO_RESTART_BROKEN_SESSION
        } else {
            SendFlags::UNRELIABLE_NO_DELAY | SendFlags::AUTO_RESTART_BROKEN_SESSION
        };
        let who = NetworkingIdentity::new_steam_id(SteamId::from_raw(to));
        if let Err(e) = self.client.networking_messages().send_message_to_user(who, flags, data, CHANNEL) {
            log::debug!("steam send to {to} failed: {e:?}");
        }
    }

    fn receive(&mut self) -> Vec<(PeerId, Vec<u8>)> {
        let net = self.client.networking_messages();
        let mut out = Vec::new();
        loop {
            let batch = net.receive_messages_on_channel(CHANNEL, 64);
            if batch.is_empty() {
                break;
            }
            for m in batch {
                if let Some(id) = m.identity_peer().steam_id() {
                    out.push((id.raw(), m.data().to_vec()));
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_connect_strings() {
        assert_eq!(parse_connect_lobby("+connect_lobby 109775241000000000"), Some(109775241000000000));
        assert_eq!(parse_connect_lobby("game.exe +connect_lobby 42 -windowed"), Some(42));
        assert_eq!(parse_connect_lobby("+connect_lobby"), None);
        assert_eq!(parse_connect_lobby("nothing here"), None);
    }
}
