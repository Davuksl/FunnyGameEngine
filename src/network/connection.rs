//! Network connection management
//! High-level API combining socket, replication, prediction, and interpolation

use std::collections::HashMap;
use std::time::{Duration, Instant};
use cgmath::Vector3;
use crate::network::{
    socket::{ClientSocket, ServerSocket, GameSocket},
    replication::{ReplicationManager, ReplicationReceiver, ReplicationPriority},
    prediction::{PredictionSystem, InputFrame, ServerPrediction, PredictedState},
    interpolation::{InterpolationManager, InterpolatedState, EntitySnapshot},
    delta_compression::DeltaCompressor,
    EntityState,
    config::*,
};
use crate::types::EntityCategory;
use crate::network::packet::{PacketType, AudioTriggerType};

/// Client-side network connection
pub struct NetworkClient {
    socket: ClientSocket,
    replication: ReplicationReceiver,
    prediction: PredictionSystem,
    interpolation: InterpolationManager,
    delta_compressor: DeltaCompressor,
    local_player_id: Option<u32>,
    last_input_sequence: u32,
    last_server_sequence: u32,
    rtt: f32,
    last_ping_time: Instant,
}

impl NetworkClient {
    pub fn new(server_addr: &str, local_addr: &str) -> std::io::Result<Self> {
        let socket = ClientSocket::new(server_addr, local_addr)?;
        Ok(Self {
            socket,
            replication: ReplicationReceiver::new(),
            prediction: PredictionSystem::new(),
            interpolation: InterpolationManager::new(INTERPOLATION_DELAY_MS, 128),
            delta_compressor: DeltaCompressor::new(60),
            local_player_id: None,
            last_input_sequence: 0,
            last_server_sequence: 0,
            rtt: 0.0,
            last_ping_time: Instant::now(),
        })
    }

    pub fn connect(&mut self) -> std::io::Result<()> {
        self.socket.connect()
    }

    pub fn update(&mut self, dt: f32) -> std::io::Result<NetworkClientUpdate> {
        // 1. Send ping periodically
        if self.last_ping_time.elapsed() > Duration::from_secs(1) {
            self.socket.socket_mut().send_ping()?;
            self.last_ping_time = Instant::now();
        }

        // 2. Run prediction for local player
        let predicted_state = self.prediction.predict(dt);

        // 3. Send pending inputs to server
        let pending_inputs = self.prediction.get_pending_inputs(self.last_server_sequence);
        for input in &pending_inputs {
            let input_data = serialize_input(input);
            self.socket.send_input(&input_data)?;
        }
        if !pending_inputs.is_empty() {
            self.last_input_sequence = pending_inputs.last().unwrap().sequence;
        }

        // 4. Resend unacked packets
        self.socket.socket_mut().resend_unacked(RESEND_TIMEOUT_MS)?;

        // 5. Process incoming packets
        let packets = self.socket.update()?;
        let mut update = NetworkClientUpdate::default();
        
        for packet in packets {
            match packet.header.packet_type {
                t if t == PacketType::Connect as u8 => {
                    // Connection accepted
                    if packet.payload.len() >= 4 {
                        self.local_player_id = Some(u32::from_le_bytes([
                            packet.payload[0], packet.payload[1], 
                            packet.payload[2], packet.payload[3]
                        ]));
                        
                        // Initialize prediction with spawn position
                        if packet.payload.len() >= 16 {
                            let x = f32::from_le_bytes([
                                packet.payload[4], packet.payload[5], 
                                packet.payload[6], packet.payload[7]
                            ]);
                            let y = f32::from_le_bytes([
                                packet.payload[8], packet.payload[9], 
                                packet.payload[10], packet.payload[11]
                            ]);
                            let z = f32::from_le_bytes([
                                packet.payload[12], packet.payload[13], 
                                packet.payload[14], packet.payload[15]
                            ]);
                            self.prediction.set_initial_state(
                                Vector3::new(x, y, z),
                                Vector3::new(0.0, 0.0, 0.0)
                            );
                        }
                    }
                    update.connected = true;
                }
                t if t == PacketType::Disconnect as u8 => {
                    update.disconnected = true;
                }
                t if t == PacketType::EntityState as u8 || t == PacketType::DeltaSnapshot as u8 => {
                    // Process entity state updates
                    let updated = self.replication.process_delta_snapshot(&packet);
                    for state in updated {
                        // Add to interpolation buffer
                        let snapshot = EntitySnapshot {
                            sequence: packet.header.sequence,
                            timestamp: packet.header.timestamp,
                            state: state.clone(),
                        };
                        self.interpolation.add_snapshot(state.entity_id, snapshot);
                    }
                    update.entities_updated = true;
                }
                t if t == PacketType::Pong as u8 => {
                    // Calculate RTT
                    let rtt = self.last_ping_time.elapsed().as_millis() as f32;
                    self.rtt = self.rtt * 0.9 + rtt * 0.1;
                }
                t if t == PacketType::AudioTrigger as u8 => {
                    update.audio_triggers.push(deserialize_audio_trigger(&packet.payload));
                }
                _ => {}
            }
        }

        // 6. Reconcile prediction with server state
        if let Some(server_state) = self.replication.entities().get(&self.local_player_id.unwrap_or(0)) {
            let pred_state = PredictedState {
                position: server_state.position,
                velocity: server_state.velocity,
                rotation: server_state.rotation,
                on_ground: server_state.velocity.y.abs() < 0.1,
                sequence: server_state.timestamp as u32,
            };
            self.prediction.receive_server_state(pred_state, self.last_server_sequence);
            self.prediction.reconcile();
        }

        // 7. Get interpolated states for rendering
        let render_time = current_timestamp();
        update.interpolated_states = self.interpolation.get_all_interpolated(render_time);

        update.predicted_state = Some(predicted_state);
        update.rtt = self.rtt;
        update.local_player_id = self.local_player_id;

        Ok(update)
    }

    pub fn add_input(&mut self, input: InputFrame) {
        self.prediction.add_input(input);
    }

    pub fn send_audio_trigger(&mut self, trigger_type: AudioTriggerType, position: Vector3<f32>, intensity: f32) -> std::io::Result<()> {
        self.socket.socket_mut().send_audio_trigger(trigger_type, position, intensity)?;
        Ok(())
    }

    pub fn is_connected(&self) -> bool {
        self.socket.is_connected()
    }

    pub fn local_player_id(&self) -> Option<u32> {
        self.local_player_id
    }

    pub fn rtt(&self) -> f32 {
        self.rtt
    }
}

/// Server-side network connection
pub struct NetworkServer {
    socket: ServerSocket,
    replication: ReplicationManager,
    prediction: HashMap<u32, ServerPrediction>, // client_id -> prediction
    delta_compressor: DeltaCompressor,
    entity_id_counter: u32,
    tick_rate: f32,
    last_tick: Instant,
}

impl NetworkServer {
    pub fn new(addr: &str, tick_rate: f32) -> std::io::Result<Self> {
        let socket = ServerSocket::new(addr)?;
        Ok(Self {
            socket,
            replication: ReplicationManager::new(),
            prediction: HashMap::new(),
            delta_compressor: DeltaCompressor::new(60),
            entity_id_counter: 1000, // Start entities at 1000
            tick_rate,
            last_tick: Instant::now(),
        })
    }

    pub fn update(&mut self, dt: f32) -> std::io::Result<NetworkServerUpdate> {
        let mut update = NetworkServerUpdate::default();

        // Process incoming packets
        let packets = self.socket.update()?;
        
        for (client_id, packet) in packets {
            match packet.header.packet_type {
                t if t == PacketType::Input as u8 => {
                    // Process client input
                    let inputs = deserialize_inputs(&packet.payload);
                    if let Some(pred) = self.prediction.get_mut(&client_id) {
                        let state = pred.process_inputs(&inputs, dt);
                        update.player_states.push((client_id, state));
                    }
                }
                t if t == PacketType::AudioTrigger as u8 => {
                    // Broadcast audio trigger to other clients
                    let trigger = deserialize_audio_trigger(&packet.payload);
                    update.audio_triggers.push((client_id, trigger));
                }
                _ => {}
            }
        }

        // Run server tick
        let tick_interval = 1.0 / self.tick_rate;
        if self.last_tick.elapsed().as_secs_f32() >= tick_interval {
            self.run_tick();
            self.last_tick = Instant::now();
            update.tick_executed = true;
        }

        // Build replication packets
        let repl_packets = self.replication.build_replication_packets();
        for packet in repl_packets {
            self.socket.broadcast(&packet)?;
        }

        // Broadcast audio triggers
        for (sender_id, trigger) in &update.audio_triggers {
            let packet = crate::network::packet::NetworkPacket::audio_trigger(
                trigger.trigger_type, trigger.position, trigger.intensity
            );
            // Collect client IDs first to avoid borrow conflict
            let client_ids: Vec<u32> = self.socket.clients()
                .values()
                .filter(|c| c.id != *sender_id)
                .map(|c| c.id)
                .collect();
            for client_id in client_ids {
                self.socket.send_to_client(client_id, &packet)?;
            }
        }

        update.entity_count = self.replication.entity_count();
        
        Ok(update)
    }

    fn run_tick(&mut self) {
        // Server-side physics tick would go here
        // For now, just update replication from server entities
    }

    pub fn register_entity(
        &mut self,
        category: EntityCategory,
        position: Vector3<f32>,
        priority: ReplicationPriority,
    ) -> u32 {
        let entity_id = self.entity_id_counter;
        self.entity_id_counter += 1;
        
        self.replication.register_entity(entity_id, category, priority);
        self.replication.update_entity_state(
            entity_id,
            position,
            Vector3::new(0.0, 0.0, 0.0),
            Vector3::new(0.0, 0.0, 0.0),
            100.0,
            1.0,
            false,
        );
        
        entity_id
    }

    pub fn update_entity(&mut self, entity_id: u32, position: Vector3<f32>, velocity: Vector3<f32>, 
                         rotation: Vector3<f32>, health: f32, liquid_level: f32, is_leaking: bool) {
        self.replication.update_entity_state(entity_id, position, rotation, velocity, health, liquid_level, is_leaking);
    }

    pub fn remove_entity(&mut self, entity_id: u32) {
        self.replication.unregister_entity(entity_id);
        self.delta_compressor.remove_entity(entity_id);
    }

    pub fn get_client_count(&self) -> usize {
        self.socket.clients().len()
    }
}

/// Update result from client
#[derive(Debug, Default)]
pub struct NetworkClientUpdate {
    pub connected: bool,
    pub disconnected: bool,
    pub entities_updated: bool,
    pub interpolated_states: Vec<(u32, InterpolatedState)>,
    pub predicted_state: Option<PredictedState>,
    pub audio_triggers: Vec<AudioTrigger>,
    pub rtt: f32,
    pub local_player_id: Option<u32>,
}

/// Update result from server
#[derive(Debug, Default)]
pub struct NetworkServerUpdate {
    pub tick_executed: bool,
    pub entity_count: usize,
    pub player_states: Vec<(u32, PredictedState)>,
    pub audio_triggers: Vec<(u32, AudioTrigger)>,
}

/// Audio trigger for network sync
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AudioTrigger {
    pub trigger_type: AudioTriggerType,
    pub position: Vector3<f32>,
    pub intensity: f32,
}

/// Serialize input frame to bytes
fn serialize_input(input: &InputFrame) -> Vec<u8> {
    let mut buf = Vec::new();
    buf.extend_from_slice(&input.sequence.to_le_bytes());
    buf.extend_from_slice(&input.timestamp.to_le_bytes());
    
    let mut flags = 0u8;
    if input.move_forward { flags |= 0x01; }
    if input.move_backward { flags |= 0x02; }
    if input.move_left { flags |= 0x04; }
    if input.move_right { flags |= 0x08; }
    if input.jump { flags |= 0x10; }
    if input.crouch { flags |= 0x20; }
    buf.push(flags);
    
    buf.extend_from_slice(&input.yaw.to_le_bytes());
    buf.extend_from_slice(&input.pitch.to_le_bytes());
    
    buf
}

/// Deserialize input frames from bytes
fn deserialize_inputs(data: &[u8]) -> Vec<InputFrame> {
    let mut inputs = Vec::new();
    let mut offset = 0;
    
    while offset + 18 <= data.len() { // 4 + 8 + 1 + 4 + 4 = 21 bytes per input
        let sequence = u32::from_le_bytes([
            data[offset], data[offset+1], data[offset+2], data[offset+3]
        ]); offset += 4;
        
        let timestamp = u64::from_le_bytes([
            data[offset], data[offset+1], data[offset+2], data[offset+3],
            data[offset+4], data[offset+5], data[offset+6], data[offset+7]
        ]); offset += 8;
        
        let flags = data[offset]; offset += 1;
        
        let yaw = f32::from_le_bytes([data[offset], data[offset+1], data[offset+2], data[offset+3]]); offset += 4;
        let pitch = f32::from_le_bytes([data[offset], data[offset+1], data[offset+2], data[offset+3]]); offset += 4;
        
        let mut input = InputFrame::new(sequence);
        input.timestamp = timestamp;
        input.move_forward = flags & 0x01 != 0;
        input.move_backward = flags & 0x02 != 0;
        input.move_left = flags & 0x04 != 0;
        input.move_right = flags & 0x08 != 0;
        input.jump = flags & 0x10 != 0;
        input.crouch = flags & 0x20 != 0;
        input.yaw = yaw;
        input.pitch = pitch;
        
        inputs.push(input);
    }
    
    inputs
}

/// Deserialize audio trigger from bytes
fn deserialize_audio_trigger(data: &[u8]) -> AudioTrigger {
    if data.len() < 14 {
        return AudioTrigger {
            trigger_type: AudioTriggerType::PhysicsImpact,
            position: Vector3::new(0.0, 0.0, 0.0),
            intensity: 1.0,
        };
    }
    
    let trigger_type = match data[0] {
        0 => AudioTriggerType::PhysicsImpact,
        1 => AudioTriggerType::CrateDestruction,
        2 => AudioTriggerType::BottleLeakDrip,
        3 => AudioTriggerType::ExplosionBlast,
        _ => AudioTriggerType::PhysicsImpact,
    };
    
    let position = Vector3::new(
        f32::from_le_bytes([data[1], data[2], data[3], data[4]]),
        f32::from_le_bytes([data[5], data[6], data[7], data[8]]),
        f32::from_le_bytes([data[9], data[10], data[11], data[12]]),
    );
    
    let intensity = f32::from_le_bytes([data[13], data[14], data[15], data[16]]);
    
    AudioTrigger { trigger_type, position, intensity }
}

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
    fn test_input_serialization() {
        let mut input = InputFrame::new(42);
        input.move_forward = true;
        input.move_right = true;
        input.jump = true;
        input.yaw = 90.0;
        input.pitch = 15.0;
        
        let serialized = serialize_input(&input);
        let deserialized = deserialize_inputs(&serialized);
        
        assert_eq!(deserialized.len(), 1);
        let out = &deserialized[0];
        assert_eq!(out.sequence, 42);
        assert!(out.move_forward);
        assert!(out.move_right);
        assert!(out.jump);
        assert!(!out.move_left);
        assert!(!out.move_backward);
        assert!(!out.crouch);
        assert_eq!(out.yaw, 90.0);
        assert_eq!(out.pitch, 15.0);
    }

    #[test]
    fn test_audio_trigger_serialization() {
        let trigger = AudioTrigger {
            trigger_type: AudioTriggerType::ExplosionBlast,
            position: Vector3::new(10.0, 5.0, -3.0),
            intensity: 2.5,
        };
        
        let packet = crate::network::packet::NetworkPacket::audio_trigger(
            trigger.trigger_type, trigger.position, trigger.intensity
        );
        
        let deserialized = deserialize_audio_trigger(&packet.payload);
        assert_eq!(deserialized.trigger_type, AudioTriggerType::ExplosionBlast);
        assert_eq!(deserialized.position, trigger.position);
        assert_eq!(deserialized.intensity, trigger.intensity);
    }
}