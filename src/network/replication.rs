//! Entity state replication with delta compression
//! Handles serialization, priority-based updates, and bandwidth optimization

use std::collections::HashMap;
use cgmath::{Vector3, MetricSpace, InnerSpace};
use crate::network::{EntityState, config::*};
use crate::network::packet::{NetworkPacket, PacketType};
use crate::types::EntityCategory;

/// Replication priority for entities
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ReplicationPriority {
    Low = 0,        // Static objects, far away
    Normal = 1,     // Regular entities
    High = 2,       // Player-controlled, physics objects
    Critical = 3,   // Local player, projectiles
}

/// Entity replication info
#[derive(Debug, Clone)]
pub struct ReplicatedEntity {
    pub state: EntityState,
    pub priority: ReplicationPriority,
    pub last_sent_sequence: u32,
    pub last_sent_state: EntityState,
    pub dirty: bool,
    pub distance_to_observer: f32,
}

impl ReplicatedEntity {
    pub fn new(entity_id: u32, category: EntityCategory, priority: ReplicationPriority) -> Self {
        Self {
            state: EntityState::new(entity_id, category),
            priority,
            last_sent_sequence: 0,
            last_sent_state: EntityState::new(entity_id, category),
            dirty: true,
            distance_to_observer: 0.0,
        }
    }

    /// Check if state has changed significantly enough to replicate
    pub fn has_significant_change(&self) -> bool {
        if self.dirty {
            return true;
        }
        
        const POS_THRESHOLD: f32 = 0.01;
        const ROT_THRESHOLD: f32 = 0.5; // degrees
        const VEL_THRESHOLD: f32 = 0.1;
        const HEALTH_THRESHOLD: f32 = 1.0;
        const LIQUID_THRESHOLD: f32 = 0.02;

        (self.state.position - self.last_sent_state.position).magnitude() > POS_THRESHOLD ||
        (self.state.rotation - self.last_sent_state.rotation).magnitude() > ROT_THRESHOLD ||
        (self.state.velocity - self.last_sent_state.velocity).magnitude() > VEL_THRESHOLD ||
        (self.state.health - self.last_sent_state.health).abs() > HEALTH_THRESHOLD ||
        (self.state.liquid_level - self.last_sent_state.liquid_level).abs() > LIQUID_THRESHOLD ||
        self.state.is_leaking != self.last_sent_state.is_leaking
    }

    /// Mark as sent with current state
    pub fn mark_sent(&mut self, sequence: u32) {
        self.last_sent_sequence = sequence;
        self.last_sent_state = self.state.clone();
        self.dirty = false;
    }

    /// Force mark as dirty (e.g., after teleport)
    pub fn force_dirty(&mut self) {
        self.dirty = true;
    }
}

/// Replication manager handles entity state replication
pub struct ReplicationManager {
    entities: HashMap<u32, ReplicatedEntity>,
    observer_position: Vector3<f32>,
    sequence_counter: u32,
    bandwidth_budget: usize, // bytes per update
    stats: ReplicationStats,
}

#[derive(Debug, Default, Clone)]
pub struct ReplicationStats {
    pub entities_replicated: usize,
    pub bytes_sent: usize,
    pub delta_updates: usize,
    pub full_updates: usize,
    pub skipped_updates: usize,
}

impl ReplicationManager {
    pub fn new() -> Self {
        Self {
            entities: HashMap::new(),
            observer_position: Vector3::new(0.0, 0.0, 0.0),
            sequence_counter: 0,
            bandwidth_budget: 8192, // 8KB per update
            stats: ReplicationStats::default(),
        }
    }

    pub fn set_observer_position(&mut self, position: Vector3<f32>) {
        self.observer_position = position;
        // Update distances for priority calculation
        for entity in self.entities.values_mut() {
            entity.distance_to_observer = (entity.state.position - position).magnitude();
        }
    }

    pub fn set_bandwidth_budget(&mut self, bytes: usize) {
        self.bandwidth_budget = bytes;
    }

    /// Register a new entity for replication
    pub fn register_entity(&mut self, entity_id: u32, category: EntityCategory, priority: ReplicationPriority) {
        let entity = ReplicatedEntity::new(entity_id, category, priority);
        self.entities.insert(entity_id, entity);
    }

    /// Unregister an entity
    pub fn unregister_entity(&mut self, entity_id: u32) {
        self.entities.remove(&entity_id);
    }

    /// Update entity state from physics/local simulation
    pub fn update_entity_state(
        &mut self,
        entity_id: u32,
        position: Vector3<f32>,
        rotation: Vector3<f32>,
        velocity: Vector3<f32>,
        health: f32,
        liquid_level: f32,
        is_leaking: bool,
    ) {
        if let Some(entity) = self.entities.get_mut(&entity_id) {
            entity.state.position = position;
            entity.state.rotation = rotation;
            entity.state.velocity = velocity;
            entity.state.health = health;
            entity.state.liquid_level = liquid_level;
            entity.state.is_leaking = is_leaking;
            entity.state.timestamp = current_timestamp();
            entity.distance_to_observer = (position - self.observer_position).magnitude();
            entity.dirty = true;
        }
    }

    /// Get entity state for reading
    pub fn get_entity_state(&self, entity_id: u32) -> Option<&EntityState> {
        self.entities.get(&entity_id).map(|e| &e.state)
    }

    /// Get mutable entity state
    pub fn get_entity_state_mut(&mut self, entity_id: u32) -> Option<&mut EntityState> {
        self.entities.get_mut(&entity_id).map(|e| &mut e.state)
    }

    /// Build replication packets for this tick
    pub fn build_replication_packets(&mut self) -> Vec<NetworkPacket> {
        let mut packets = Vec::new();
        let mut bytes_used = 0;
        self.stats = ReplicationStats::default();

        // Collect entities that need replication
        let mut candidates: Vec<_> = self.entities.values_mut()
            .filter(|e| e.has_significant_change())
            .collect();

        // Sort by priority (highest first), then by distance (closest first)
        candidates.sort_by(|a, b| {
            b.priority.cmp(&a.priority)
                .then_with(|| a.distance_to_observer.partial_cmp(&b.distance_to_observer).unwrap())
        });

        // Build delta snapshot
        let mut delta_entities = Vec::new();
        for entity in &mut candidates {
            let entity = entity.clone(); // Clone to avoid borrow issues
            let estimated_size = estimate_entity_packet_size(&entity.state);
            
            if bytes_used + estimated_size > self.bandwidth_budget && !delta_entities.is_empty() {
                // Send current batch as delta snapshot
                let packet = NetworkPacket::delta_snapshot(
                    &delta_entities.iter().map(|e: &ReplicatedEntity| e.state.clone()).collect::<Vec<EntityState>>(),
                    self.sequence_counter,
                );
                packets.push(packet);
                bytes_used = 0;
                delta_entities.clear();
            }

            delta_entities.push(entity);
            bytes_used += estimated_size;
            self.stats.entities_replicated += 1;
            self.stats.delta_updates += 1;
        }

        // Send remaining entities
        if !delta_entities.is_empty() {
            let packet = NetworkPacket::delta_snapshot(
                &delta_entities.iter().map(|e: &ReplicatedEntity| e.state.clone()).collect::<Vec<EntityState>>(),
                self.sequence_counter,
            );
            packets.push(packet);
        }

        // Mark sent entities
        for entity in delta_entities {
            if let Some(e) = self.entities.get_mut(&entity.state.entity_id) {
                e.mark_sent(self.sequence_counter);
            }
        }

        self.sequence_counter = self.sequence_counter.wrapping_add(1);
        
        // Calculate bytes sent
        for packet in &packets {
            self.stats.bytes_sent += packet.serialize().len();
        }

        packets
    }

    /// Build full snapshot (for new connections)
    pub fn build_full_snapshot(&mut self) -> Vec<NetworkPacket> {
        let mut packets = Vec::new();
        let entities: Vec<_> = self.entities.values().map(|e| e.state.clone()).collect();
        
        // Split into chunks if too many entities
        for chunk in entities.chunks(MAX_DELTA_ENTITIES) {
            let packet = NetworkPacket::delta_snapshot(chunk, self.sequence_counter);
            packets.push(packet);
            self.sequence_counter = self.sequence_counter.wrapping_add(1);
        }
        
        self.stats.full_updates += 1;
        packets
    }

    pub fn stats(&self) -> &ReplicationStats {
        &self.stats
    }

    pub fn entity_count(&self) -> usize {
        self.entities.len()
    }
}

/// Estimate packet size for an entity state
fn estimate_entity_packet_size(state: &EntityState) -> usize {
    // EntityState serialization: 4 + 1 + 3*4 + 3*4 + 3*4 + 4 + 4 + 1 + 8 = 54 bytes
    // Plus delta snapshot overhead
    64
}

fn current_timestamp() -> u64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

/// Client-side replication receiver
pub struct ReplicationReceiver {
    entities: HashMap<u32, EntityState>,
    last_received_sequence: u32,
    snapshot_history: Vec<Snapshot>,
    max_history: usize,
}

#[derive(Debug, Clone)]
pub struct Snapshot {
    pub sequence: u32,
    pub timestamp: u64,
    pub entities: HashMap<u32, EntityState>,
}

impl ReplicationReceiver {
    pub fn new() -> Self {
        Self {
            entities: HashMap::new(),
            last_received_sequence: 0,
            snapshot_history: Vec::new(),
            max_history: 128,
        }
    }

    /// Process incoming delta snapshot
    pub fn process_delta_snapshot(&mut self, packet: &NetworkPacket) -> Vec<EntityState> {
        if packet.payload.len() < 6 { // base_sequence (4) + count (2)
            return Vec::new();
        }

        let base_sequence = u32::from_le_bytes([
            packet.payload[0], packet.payload[1], packet.payload[2], packet.payload[3]
        ]);
        let count = u16::from_le_bytes([packet.payload[4], packet.payload[5]]) as usize;
        
        let mut updated = Vec::new();
        let mut offset = 6;

        for _ in 0..count {
            if offset + 54 > packet.payload.len() {
                break;
            }
            
            if let Some(state) = deserialize_entity_state(&packet.payload[offset..]) {
                self.entities.insert(state.entity_id, state.clone());
                updated.push(state);
                offset += 54; // EntityState serialized size
            }
        }

        // Store snapshot for interpolation
        let snapshot = Snapshot {
            sequence: packet.header.sequence,
            timestamp: packet.header.timestamp,
            entities: self.entities.clone(),
        };
        
        self.snapshot_history.push(snapshot);
        if self.snapshot_history.len() > self.max_history {
            self.snapshot_history.remove(0);
        }

        self.last_received_sequence = packet.header.sequence;
        updated
    }

    /// Get current entity state
    pub fn get_entity(&self, entity_id: u32) -> Option<&EntityState> {
        self.entities.get(&entity_id)
    }

    /// Get all entities
    pub fn entities(&self) -> &HashMap<u32, EntityState> {
        &self.entities
    }

    /// Get snapshot history for interpolation
    pub fn snapshot_history(&self) -> &[Snapshot] {
        &self.snapshot_history
    }

    pub fn last_sequence(&self) -> u32 {
        self.last_received_sequence
    }
}

/// Deserialize entity state from bytes
fn deserialize_entity_state(data: &[u8]) -> Option<EntityState> {
    if data.len() < 54 {
        return None;
    }
    
    let entity_id = u32::from_le_bytes([data[0], data[1], data[2], data[3]]);
    let category = match data[4] {
        0 => EntityCategory::Standard,
        1 => EntityCategory::DestructibleCrate,
        2 => EntityCategory::WaterBottle,
        3 => EntityCategory::WaterPlane,
        4 => EntityCategory::RagdollBone,
        5 => EntityCategory::Structure,
        6 => EntityCategory::NetworkRemotePlayer,
        7 => EntityCategory::AudioEmitter,
        _ => EntityCategory::Standard,
    };
    
    let position = Vector3::new(
        f32::from_le_bytes([data[5], data[6], data[7], data[8]]),
        f32::from_le_bytes([data[9], data[10], data[11], data[12]]),
        f32::from_le_bytes([data[13], data[14], data[15], data[16]]),
    );
    
    let rotation = Vector3::new(
        f32::from_le_bytes([data[17], data[18], data[19], data[20]]),
        f32::from_le_bytes([data[21], data[22], data[23], data[24]]),
        f32::from_le_bytes([data[25], data[26], data[27], data[28]]),
    );
    
    let velocity = Vector3::new(
        f32::from_le_bytes([data[29], data[30], data[31], data[32]]),
        f32::from_le_bytes([data[33], data[34], data[35], data[36]]),
        f32::from_le_bytes([data[37], data[38], data[39], data[40]]),
    );
    
    let health = f32::from_le_bytes([data[41], data[42], data[43], data[44]]);
    let liquid_level = f32::from_le_bytes([data[45], data[46], data[47], data[48]]);
    let is_leaking = data[49] != 0;
    let timestamp = u64::from_le_bytes([
        data[50], data[51], data[52], data[53], 0, 0, 0, 0
    ]);

    Some(EntityState {
        entity_id,
        category,
        position,
        rotation,
        velocity,
        health,
        liquid_level,
        is_leaking,
        timestamp,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use cgmath::Vector3;
    use crate::types::EntityCategory;

    #[test]
    fn test_replication_manager() {
        let mut manager = ReplicationManager::new();
        manager.register_entity(1, EntityCategory::Standard, ReplicationPriority::Normal);
        manager.register_entity(2, EntityCategory::NetworkRemotePlayer, ReplicationPriority::Critical);
        
        manager.update_entity_state(
            1, 
            Vector3::new(1.0, 2.0, 3.0),
            Vector3::new(0.0, 45.0, 0.0),
            Vector3::new(0.1, 0.0, 0.0),
            100.0,
            1.0,
            false,
        );
        
        let packets = manager.build_replication_packets();
        assert!(!packets.is_empty());
    }

    #[test]
    fn test_replication_receiver() {
        let mut receiver = ReplicationReceiver::new();
        let mut manager = ReplicationManager::new();
        manager.register_entity(1, EntityCategory::Standard, ReplicationPriority::Normal);
        manager.update_entity_state(
            1,
            Vector3::new(5.0, 0.0, 0.0),
            Vector3::new(0.0, 0.0, 0.0),
            Vector3::new(0.0, 0.0, 0.0),
            100.0,
            1.0,
            false,
        );
        
        let packets = manager.build_replication_packets();
        for packet in packets {
            let updated = receiver.process_delta_snapshot(&packet);
            assert_eq!(updated.len(), 1);
        }
        
        let entity = receiver.get_entity(1);
        assert!(entity.is_some());
        assert_eq!(entity.unwrap().position.x, 5.0);
    }

    #[test]
    fn test_entity_significant_change() {
        let mut entity = ReplicatedEntity::new(1, EntityCategory::Standard, ReplicationPriority::Normal);
        entity.state.position = Vector3::new(0.0, 0.0, 0.0);
        entity.last_sent_state = entity.state.clone();
        entity.dirty = false; // Mark as clean after initial sync
        
        // Small change - should not be significant
        entity.state.position = Vector3::new(0.005, 0.0, 0.0);
        assert!(!entity.has_significant_change());
        
        // Large change - should be significant
        entity.state.position = Vector3::new(1.0, 0.0, 0.0);
        assert!(entity.has_significant_change());
    }
}