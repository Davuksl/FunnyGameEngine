//! Packet definitions for network communication
//! Implements packet sequencing, ack/nack, and reliability layer

use crate::types::NetworkSyncPacket;
use crate::network::config::*;
use cgmath::Vector3;
use crate::types::EntityCategory;
use std::collections::VecDeque;

/// Packet type identifiers
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[repr(u8)]
pub enum PacketType {
    Connect = 0x01,
    Disconnect = 0x02,
    Ack = 0x03,
    Nack = 0x04,
    EntityState = 0x10,
    EntityCreate = 0x11,
    EntityDestroy = 0x12,
    Input = 0x20,
    Ping = 0x30,
    Pong = 0x31,
    DeltaSnapshot = 0x40,
    FullSnapshot = 0x41,
    AudioTrigger = 0x50,
}

/// Packet header with sequencing and reliability
#[derive(Debug, Clone, Copy, PartialEq)]
#[repr(C, packed)]
pub struct PacketHeader {
    pub packet_type: u8,
    pub sequence: u32,
    pub ack_sequence: u32,
    pub ack_bitfield: u64, // 64-bit bitfield for selective ACKs
    pub timestamp: u64,
    pub payload_size: u16,
    pub crc16: u16,
}

impl PacketHeader {
    pub const SIZE: usize = 29; // 1 + 4 + 4 + 8 + 8 + 2 + 2 = 29 (packed, no padding)

    pub fn new(packet_type: PacketType, sequence: u32, ack_sequence: u32, ack_bitfield: u64, payload_size: u16) -> Self {
        let timestamp = current_timestamp();
        let mut header = Self {
            packet_type: packet_type as u8,
            sequence,
            ack_sequence,
            ack_bitfield,
            timestamp,
            payload_size,
            crc16: 0,
        };
        header.crc16 = header.compute_crc();
        header
    }

    fn compute_crc(&self) -> u16 {
        let mut crc = 0xFFFFu16;
        let bytes = unsafe {
            std::slice::from_raw_parts(
                self as *const Self as *const u8,
                Self::SIZE - 2 // Exclude CRC itself
            )
        };
        for &byte in bytes {
            crc ^= (byte as u16) << 8;
            for _ in 0..8 {
                if crc & 0x8000 != 0 {
                    crc = (crc << 1) ^ 0x1021;
                } else {
                    crc <<= 1;
                }
            }
        }
        crc
    }

    pub fn verify_crc(&self) -> bool {
        self.crc16 == self.compute_crc()
    }
}

/// Reliable packet tracking for resend logic
#[derive(Debug, Clone)]
pub struct ReliablePacket {
    pub header: PacketHeader,
    pub payload: Vec<u8>,
    pub send_time: u64,
    pub resend_count: u8,
    pub acknowledged: bool,
}

impl ReliablePacket {
    pub fn serialize(&self) -> Vec<u8> {
        let mut buf = Vec::with_capacity(PacketHeader::SIZE + self.payload.len());
        unsafe {
            let header_ptr = &self.header as *const PacketHeader as *const u8;
            let header_bytes = std::slice::from_raw_parts(header_ptr, PacketHeader::SIZE);
            buf.extend_from_slice(header_bytes);
        }
        buf.extend_from_slice(&self.payload);
        buf
    }
}

/// Packet buffer for incoming/outgoing packets
#[derive(Debug, Clone)]
pub struct PacketBuffer {
    pub packets: VecDeque<ReliablePacket>,
    pub sequence: u32,
    pub remote_sequence: u32,
    pub remote_ack_bitfield: u64,
}

impl PacketBuffer {
    pub fn new() -> Self {
        Self {
            packets: VecDeque::with_capacity(ACK_WINDOW_SIZE),
            sequence: 0,
            remote_sequence: 0,
            remote_ack_bitfield: 0,
        }
    }

    pub fn next_sequence(&mut self) -> u32 {
        let seq = self.sequence;
        self.sequence = self.sequence.wrapping_add(1);
        seq
    }

    pub fn add_outgoing(&mut self, packet_type: PacketType, payload: Vec<u8>) -> u32 {
        let sequence = self.next_sequence();
        let header = PacketHeader::new(
            packet_type,
            sequence,
            self.remote_sequence,
            self.remote_ack_bitfield,
            payload.len() as u16,
        );
        let packet = ReliablePacket {
            header,
            payload,
            send_time: current_timestamp(),
            resend_count: 0,
            acknowledged: false,
        };
        self.packets.push_back(packet);
        sequence
    }

    pub fn process_ack(&mut self, ack_seq: u32, ack_bitfield: u64) {
        self.remote_sequence = ack_seq;
        self.remote_ack_bitfield = ack_bitfield;

        // Mark packets as acknowledged
        let mut i = 0;
        while i < self.packets.len() {
            let packet = &self.packets[i];
            let diff = ack_seq.wrapping_sub(packet.header.sequence);
            
            if diff == 0 || (diff < 64 && (ack_bitfield & (1u64 << diff)) != 0) {
                // Packet acknowledged
                self.packets.remove(i);
            } else {
                i += 1;
            }
        }
    }

    pub fn get_resend_packets(&mut self, now: u64, timeout_ms: u64) -> Vec<ReliablePacket> {
        let mut resend = Vec::new();
        for packet in &mut self.packets {
            if !packet.acknowledged && now.saturating_sub(packet.send_time) >= timeout_ms {
                if packet.resend_count < 5 {
                    packet.resend_count += 1;
                    packet.send_time = now;
                    resend.push(packet.clone());
                }
            }
        }
        resend
    }
}

/// Complete network packet with header and payload
#[derive(Debug, Clone)]
pub struct NetworkPacket {
    pub header: PacketHeader,
    pub payload: Vec<u8>,
}

impl NetworkPacket {
    pub fn new(packet_type: PacketType, sequence: u32, ack_sequence: u32, ack_bitfield: u64, payload: Vec<u8>) -> Self {
        let header = PacketHeader::new(packet_type, sequence, ack_sequence, ack_bitfield, payload.len() as u16);
        Self { header, payload }
    }

    pub fn serialize(&self) -> Vec<u8> {
        let mut buf = Vec::with_capacity(PacketHeader::SIZE + self.payload.len());
        // Serialize header (unsafe but packed)
        unsafe {
            let header_ptr = &self.header as *const PacketHeader as *const u8;
            let header_bytes = std::slice::from_raw_parts(header_ptr, PacketHeader::SIZE);
            buf.extend_from_slice(header_bytes);
        }
        buf.extend_from_slice(&self.payload);
        buf
    }

    pub fn deserialize(data: &[u8]) -> Option<Self> {
        if data.len() < PacketHeader::SIZE {
            return None;
        }
        let header = unsafe {
            *(data.as_ptr() as *const PacketHeader)
        };
        if !header.verify_crc() {
            return None;
        }
        let payload_size = header.payload_size as usize;
        if data.len() < PacketHeader::SIZE + payload_size {
            return None;
        }
        let payload = data[PacketHeader::SIZE..PacketHeader::SIZE + payload_size].to_vec();
        Some(Self { header, payload })
    }

    /// Create an entity state packet
    pub fn entity_state(state: &crate::network::EntityState) -> Self {
        let payload = state.serialize_payload();
        Self::new(
            PacketType::EntityState,
            0, // Will be set by buffer
            0,
            0,
            payload,
        )
    }

    /// Create a delta snapshot packet
    pub fn delta_snapshot(entities: &[crate::network::EntityState], base_sequence: u32) -> Self {
        let mut payload = Vec::new();
        payload.extend_from_slice(&base_sequence.to_le_bytes());
        payload.extend_from_slice(&(entities.len() as u16).to_le_bytes());
        for entity in entities {
            payload.extend_from_slice(&entity.serialize_payload());
        }
        Self::new(PacketType::DeltaSnapshot, 0, 0, 0, payload)
    }

    /// Create an audio trigger packet
    pub fn audio_trigger(trigger_type: AudioTriggerType, position: Vector3<f32>, intensity: f32) -> Self {
        let mut payload = Vec::new();
        payload.extend_from_slice(&(trigger_type as u8).to_le_bytes());
        payload.extend_from_slice(&position.x.to_le_bytes());
        payload.extend_from_slice(&position.y.to_le_bytes());
        payload.extend_from_slice(&position.z.to_le_bytes());
        payload.extend_from_slice(&intensity.to_le_bytes());
        Self::new(PacketType::AudioTrigger, 0, 0, 0, payload)
    }
}

/// Audio trigger types for networked audio
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum AudioTriggerType {
    PhysicsImpact = 0,
    CrateDestruction = 1,
    BottleLeakDrip = 2,
    ExplosionBlast = 3,
}

/// Get current timestamp in milliseconds
fn current_timestamp() -> u64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

#[cfg(test)]
mod tests {
    use super::*;
    use cgmath::Vector3;
    use crate::types::EntityCategory;

    #[test]
    fn test_packet_header_crc() {
        let header = PacketHeader::new(PacketType::EntityState, 42, 41, 0xFFFF_FFFF_FFFF_FFFF, 100);
        assert!(header.verify_crc());
    }

    #[test]
    fn test_packet_serialization() {
        let state = crate::network::EntityState::new(1, EntityCategory::Standard);
        let packet = NetworkPacket::entity_state(&state);
        let serialized = packet.serialize();
        let deserialized = NetworkPacket::deserialize(&serialized);
        assert!(deserialized.is_some());
        let deser_packet = deserialized.unwrap();
        let seq = deser_packet.header.sequence;
        let orig_seq = packet.header.sequence;
        assert_eq!(seq, orig_seq);
    }

    #[test]
    fn test_packet_buffer() {
        let mut buffer = PacketBuffer::new();
        let seq = buffer.add_outgoing(PacketType::EntityState, vec![1, 2, 3, 4]);
        assert_eq!(buffer.sequence, 1);
        assert_eq!(seq, 0);
        
        // Process ack
        buffer.process_ack(0, 0);
        assert_eq!(buffer.packets.len(), 0);
    }

    #[test]
    fn test_audio_trigger_packet() {
        let packet = NetworkPacket::audio_trigger(
            AudioTriggerType::ExplosionBlast,
            Vector3::new(1.0, 2.0, 3.0),
            1.5,
        );
        let serialized = packet.serialize();
        let deserialized = NetworkPacket::deserialize(&serialized);
        assert!(deserialized.is_some());
    }
}