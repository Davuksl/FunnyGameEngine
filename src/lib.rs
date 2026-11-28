//! FunnyGameEngine - Networking & Audio Systems

pub mod types;
pub mod network;
pub mod audio;

#[cfg(test)]
mod integration_tests {
    use crate::network::{EntityState, config::*};
    use crate::network::packet::{NetworkPacket, PacketType};
    use crate::network::replication::ReplicationManager;
    use crate::network::prediction::PredictionSystem;
    use crate::network::interpolation::InterpolationManager;
    use crate::network::delta_compression::DeltaCompressor;
    use crate::audio::{AudioEngine, AudioTriggerType};
    use crate::audio::triggers::TriggerManager;
    use cgmath::Vector3;
    use crate::types::EntityCategory;

    #[test]
    fn test_full_network_pipeline() {
        // Test replication
        let mut repl = ReplicationManager::new();
        repl.register_entity(1, EntityCategory::Standard, crate::network::replication::ReplicationPriority::Normal);
        repl.update_entity_state(1, Vector3::new(1.0, 2.0, 3.0), Vector3::new(0.0, 0.0, 0.0), Vector3::new(0.1, 0.0, 0.0), 100.0, 1.0, false);
        
        let packets = repl.build_replication_packets();
        assert!(!packets.is_empty());
        
        // Test delta compression
        let mut delta = DeltaCompressor::new(60);
        let state = EntityState::new(1, EntityCategory::Standard);
        let compressed = delta.compress(&state);
        let decompressed = delta.decompress(&compressed);
        assert_eq!(decompressed.entity_id, 1);
        
        // Test prediction
        let mut pred = PredictionSystem::new();
        pred.set_initial_state(Vector3::new(0.0, 1.0, 0.0), Vector3::new(0.0, 0.0, 0.0));
        
        // Test interpolation
        let mut interp = InterpolationManager::new(100.0, 64);
        
        // Test audio engine
        let mut audio = AudioEngine::new();
        audio.play_trigger(AudioTriggerType::ExplosionBlast, Vector3::new(10.0, 0.0, 0.0), 1.0);
        assert_eq!(audio.active_source_count(), 1);
        
        // Test trigger manager
        let mut triggers = TriggerManager::new(100);
        let src = triggers.trigger_physics_impact(Vector3::new(0.0, 0.0, 0.0), 10.0, crate::audio::triggers::ImpactMaterial::Wood);
        assert!(src.is_some());
    }

    #[test]
    fn test_audio_network_integration() {
        let mut audio = AudioEngine::new();
        let packet = NetworkPacket::audio_trigger(AudioTriggerType::CrateDestruction, Vector3::new(5.0, 0.0, 0.0), 1.0);
        
        // Simulate receiving audio trigger from network
        // In real usage, this would be deserialized and passed to audio engine
        assert_eq!(packet.header.packet_type, PacketType::AudioTrigger as u8);
    }
}