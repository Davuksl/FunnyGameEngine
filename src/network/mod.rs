//! Network module for FunnyGameEngine
//! Implements UDP socket handling with packet sequencing, ack/nack reliability,
//! entity state replication, client-side prediction, snapshot interpolation,
//! and delta compression.

pub mod packet;
pub mod socket;
pub mod replication;
pub mod prediction;
pub mod interpolation;
pub mod delta_compression;
pub mod connection;
pub mod interest;
pub mod bandwidth;

use cgmath::Vector3;
use crate::types::{EntityCategory, NetworkSyncPacket};

/// Represents a networked entity state that can be replicated
#[derive(Debug, Clone, PartialEq)]
pub struct EntityState {
    pub entity_id: u32,
    pub category: EntityCategory,
    pub position: Vector3<f32>,
    pub rotation: Vector3<f32>,
    pub velocity: Vector3<f32>,
    pub health: f32,
    pub liquid_level: f32,
    pub is_leaking: bool,
    pub timestamp: u64,
}

impl EntityState {
    pub fn new(entity_id: u32, category: EntityCategory) -> Self {
        Self {
            entity_id,
            category,
            position: Vector3::new(0.0, 0.0, 0.0),
            rotation: Vector3::new(0.0, 0.0, 0.0),
            velocity: Vector3::new(0.0, 0.0, 0.0),
            health: 100.0,
            liquid_level: 1.0,
            is_leaking: false,
            timestamp: 0,
        }
    }
}

impl NetworkSyncPacket for EntityState {
    fn packet_id(&self) -> u32 {
        self.entity_id
    }

    fn serialize_payload(&self) -> Vec<u8> {
        let mut buf = Vec::new();
        buf.extend_from_slice(&self.entity_id.to_le_bytes());
        buf.extend_from_slice(&(self.category as u8).to_le_bytes());
        buf.extend_from_slice(&self.position.x.to_le_bytes());
        buf.extend_from_slice(&self.position.y.to_le_bytes());
        buf.extend_from_slice(&self.position.z.to_le_bytes());
        buf.extend_from_slice(&self.rotation.x.to_le_bytes());
        buf.extend_from_slice(&self.rotation.y.to_le_bytes());
        buf.extend_from_slice(&self.rotation.z.to_le_bytes());
        buf.extend_from_slice(&self.velocity.x.to_le_bytes());
        buf.extend_from_slice(&self.velocity.y.to_le_bytes());
        buf.extend_from_slice(&self.velocity.z.to_le_bytes());
        buf.extend_from_slice(&self.health.to_le_bytes());
        buf.extend_from_slice(&self.liquid_level.to_le_bytes());
        buf.extend_from_slice(&(self.is_leaking as u8).to_le_bytes());
        buf.extend_from_slice(&self.timestamp.to_le_bytes());
        buf
    }
}

/// Network configuration constants
pub mod config {
    pub const MAX_PACKET_SIZE: usize = 1400; // MTU-safe
    pub const SEND_RATE_HZ: f32 = 60.0;
    pub const MAX_SEQUENCE: u32 = 0xFFFF_FFFF;
    pub const ACK_WINDOW_SIZE: usize = 256;
    pub const MAX_DELTA_ENTITIES: usize = 64;
    pub const INTERPOLATION_DELAY_MS: f32 = 100.0;
    pub const PREDICTION_FRAMES: usize = 4;
    pub const RESEND_TIMEOUT_MS: u64 = 50;
}