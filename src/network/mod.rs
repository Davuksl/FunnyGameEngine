//! Networking: wire protocol, transports (Steam P2P / loopback) and the co-op session.
pub mod protocol;
pub mod session;
#[cfg(feature = "steam")]
pub mod steam;
pub mod transport;

use cgmath::Vector3;
use crate::types::NetworkSyncPacket;

#[derive(Debug, Clone, PartialEq)]
pub struct EntityStatePacket {
    pub entity_id: u32,
    pub position: Vector3<f32>,
    pub velocity: Vector3<f32>,
    pub health: f32,
    pub liquid_level: f32,
    pub is_leaking: bool,
}

impl NetworkSyncPacket for EntityStatePacket {
    fn packet_id(&self) -> u32 {
        0x1001
    }

    fn serialize_payload(&self) -> Vec<u8> {
        let mut buf = Vec::with_capacity(32);
        buf.extend_from_slice(&self.entity_id.to_le_bytes());
        buf.extend_from_slice(&self.position.x.to_le_bytes());
        buf.extend_from_slice(&self.position.y.to_le_bytes());
        buf.extend_from_slice(&self.position.z.to_le_bytes());
        buf.extend_from_slice(&self.velocity.x.to_le_bytes());
        buf.extend_from_slice(&self.velocity.y.to_le_bytes());
        buf.extend_from_slice(&self.velocity.z.to_le_bytes());
        buf.extend_from_slice(&self.health.to_le_bytes());
        buf.extend_from_slice(&self.liquid_level.to_le_bytes());
        buf.push(if self.is_leaking { 1 } else { 0 });
        buf
    }
}

impl EntityStatePacket {
    pub fn deserialize(bytes: &[u8]) -> Option<Self> {
        if bytes.len() < 37 {
            return None;
        }

        let entity_id = u32::from_le_bytes(bytes[0..4].try_into().ok()?);
        let px = f32::from_le_bytes(bytes[4..8].try_into().ok()?);
        let py = f32::from_le_bytes(bytes[8..12].try_into().ok()?);
        let pz = f32::from_le_bytes(bytes[12..16].try_into().ok()?);
        let vx = f32::from_le_bytes(bytes[16..20].try_into().ok()?);
        let vy = f32::from_le_bytes(bytes[20..24].try_into().ok()?);
        let vz = f32::from_le_bytes(bytes[24..28].try_into().ok()?);
        let health = f32::from_le_bytes(bytes[28..32].try_into().ok()?);
        let liquid_level = f32::from_le_bytes(bytes[32..36].try_into().ok()?);
        let is_leaking = bytes[36] == 1;

        Some(Self {
            entity_id,
            position: Vector3::new(px, py, pz),
            velocity: Vector3::new(vx, vy, vz),
            health,
            liquid_level,
            is_leaking,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_packet_serialization_roundtrip() {
        let packet = EntityStatePacket {
            entity_id: 42,
            position: Vector3::new(10.5, 2.0, -5.25),
            velocity: Vector3::new(0.0, -9.8, 1.2),
            health: 85.0,
            liquid_level: 0.65,
            is_leaking: true,
        };

        let bytes = packet.serialize_payload();
        assert_eq!(bytes.len(), 37);

        let decoded = EntityStatePacket::deserialize(&bytes).expect("Failed to deserialize");
        assert_eq!(packet, decoded);
    }
}
