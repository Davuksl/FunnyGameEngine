//! Message transport abstraction. The game logic only talks to `Transport`,
//! so it runs the same over Steam P2P and over the in-memory loopback used in tests.

use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::rc::Rc;

/// A peer's address. For Steam this is the raw 64-bit SteamID.
pub type PeerId = u64;

pub trait Transport {
    fn local_id(&self) -> PeerId;
    fn send(&mut self, to: PeerId, data: &[u8], reliable: bool);
    /// Drain everything that has arrived since the last call.
    fn receive(&mut self) -> Vec<(PeerId, Vec<u8>)>;
}

impl Transport for Box<dyn Transport> {
    fn local_id(&self) -> PeerId {
        (**self).local_id()
    }
    fn send(&mut self, to: PeerId, data: &[u8], reliable: bool) {
        (**self).send(to, data, reliable)
    }
    fn receive(&mut self) -> Vec<(PeerId, Vec<u8>)> {
        (**self).receive()
    }
}

/// No network at all (Steam not running / feature disabled).
pub struct NullTransport;

impl Transport for NullTransport {
    fn local_id(&self) -> PeerId {
        0
    }
    fn send(&mut self, _to: PeerId, _data: &[u8], _reliable: bool) {}
    fn receive(&mut self) -> Vec<(PeerId, Vec<u8>)> {
        Vec::new()
    }
}

type Mailboxes = Rc<RefCell<HashMap<PeerId, VecDeque<(PeerId, Vec<u8>)>>>>;

/// In-process "network" for tests: every endpoint created from the same hub can
/// reach every other. Can drop unreliable packets to simulate a bad connection.
#[derive(Clone, Default)]
pub struct LoopbackHub {
    boxes: Mailboxes,
    drop_every_nth_unreliable: Rc<RefCell<Option<usize>>>,
}

impl LoopbackHub {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn endpoint(&self, id: PeerId) -> LoopbackTransport {
        self.boxes.borrow_mut().entry(id).or_default();
        LoopbackTransport { id, hub: self.clone(), sent_unreliable: 0 }
    }

    pub fn set_unreliable_loss(&self, every_nth: Option<usize>) {
        *self.drop_every_nth_unreliable.borrow_mut() = every_nth;
    }
}

pub struct LoopbackTransport {
    id: PeerId,
    hub: LoopbackHub,
    sent_unreliable: usize,
}

impl Transport for LoopbackTransport {
    fn local_id(&self) -> PeerId {
        self.id
    }

    fn send(&mut self, to: PeerId, data: &[u8], reliable: bool) {
        if !reliable {
            self.sent_unreliable += 1;
            if let Some(n) = *self.hub.drop_every_nth_unreliable.borrow() {
                if self.sent_unreliable % n == 0 {
                    return;
                }
            }
        }
        if let Some(q) = self.hub.boxes.borrow_mut().get_mut(&to) {
            q.push_back((self.id, data.to_vec()));
        }
    }

    fn receive(&mut self) -> Vec<(PeerId, Vec<u8>)> {
        self.hub
            .boxes
            .borrow_mut()
            .get_mut(&self.id)
            .map(|q| q.drain(..).collect())
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loopback_delivers_to_the_right_peer() {
        let hub = LoopbackHub::new();
        let mut a = hub.endpoint(1);
        let mut b = hub.endpoint(2);
        let mut c = hub.endpoint(3);
        a.send(2, b"hi", true);
        assert_eq!(b.receive(), vec![(1, b"hi".to_vec())]);
        assert!(c.receive().is_empty());
        assert!(b.receive().is_empty(), "receive drains");
    }

    #[test]
    fn loss_only_hits_unreliable() {
        let hub = LoopbackHub::new();
        hub.set_unreliable_loss(Some(1));
        let mut a = hub.endpoint(1);
        let mut b = hub.endpoint(2);
        a.send(2, b"lost", false);
        a.send(2, b"kept", true);
        assert_eq!(b.receive(), vec![(1, b"kept".to_vec())]);
    }
}
