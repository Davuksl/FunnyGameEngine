//! Audio module for FunnyGameEngine
//! Implements spatial 3D audio with inverse-distance attenuation, stereo panning,
//! and sound trigger buses for physics impacts, crate destruction, bottle leaks, and explosions.

pub mod spatial;
pub mod triggers;
pub mod listener;
pub mod bus;
pub mod source;
pub mod occlusion;
pub mod reverb;

use cgmath::Vector3;
pub use crate::network::packet::AudioTriggerType;

/// Audio system configuration
pub mod config {
    pub const SAMPLE_RATE: u32 = 48000;
    pub const BUFFER_SIZE: usize = 1024;
    pub const MAX_SOURCES: usize = 256;
    pub const MAX_DISTANCE: f32 = 100.0;
    pub const REFERENCE_DISTANCE: f32 = 1.0;
    pub const ROLLOFF_FACTOR: f32 = 1.0;
    pub const DOPPLER_FACTOR: f32 = 1.0;
    pub const SPEED_OF_SOUND: f32 = 343.3;
}

/// Main audio engine
pub struct AudioEngine {
    listener: listener::AudioListener,
    sources: Vec<source::AudioSource>,
    buses: std::collections::HashMap<AudioBusType, bus::AudioBus>,
    master_volume: f32,
    enabled: bool,
}

/// Audio bus types for different sound categories
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AudioBusType {
    Master,
    PhysicsImpacts,
    CrateDestruction,
    BottleLeaks,
    Explosions,
    Ambient,
    UI,
}

impl AudioEngine {
    pub fn new() -> Self {
        let mut buses = std::collections::HashMap::new();
        buses.insert(AudioBusType::Master, bus::AudioBus::new(1.0));
        buses.insert(AudioBusType::PhysicsImpacts, bus::AudioBus::new(0.8));
        buses.insert(AudioBusType::CrateDestruction, bus::AudioBus::new(1.0));
        buses.insert(AudioBusType::BottleLeaks, bus::AudioBus::new(0.6));
        buses.insert(AudioBusType::Explosions, bus::AudioBus::new(1.0));
        buses.insert(AudioBusType::Ambient, bus::AudioBus::new(0.4));
        buses.insert(AudioBusType::UI, bus::AudioBus::new(0.7));

        Self {
            listener: listener::AudioListener::new(),
            sources: Vec::with_capacity(config::MAX_SOURCES),
            buses,
            master_volume: 1.0,
            enabled: true,
        }
    }

    pub fn update(&mut self, dt: f32) {
        if !self.enabled {
            return;
        }

        // Update all sources
        for source in &mut self.sources {
            source.update(dt, &self.listener);
        }

        // Remove stopped sources
        self.sources.retain(|s| !s.is_stopped());
    }

    pub fn set_listener_transform(&mut self, position: Vector3<f32>, forward: Vector3<f32>, up: Vector3<f32>, velocity: Vector3<f32>) {
        self.listener.set_transform(position, forward, up, velocity);
    }

    pub fn play_trigger(&mut self, trigger_type: AudioTriggerType, position: Vector3<f32>, intensity: f32) {
        let (bus_type, sound_id) = match trigger_type {
            AudioTriggerType::PhysicsImpact => (AudioBusType::PhysicsImpacts, "physics_impact"),
            AudioTriggerType::CrateDestruction => (AudioBusType::CrateDestruction, "crate_destroy"),
            AudioTriggerType::BottleLeakDrip => (AudioBusType::BottleLeaks, "bottle_drip"),
            AudioTriggerType::ExplosionBlast => (AudioBusType::Explosions, "explosion"),
        };

        if let Some(bus) = self.buses.get(&bus_type) {
            let source = source::AudioSource::new_spatial(
                sound_id,
                position,
                intensity,
                bus.volume(),
            );
            self.sources.push(source);
        }
    }

    pub fn play_sound(&mut self, sound_id: &str, position: Vector3<f32>, volume: f32, bus: AudioBusType) {
        if let Some(bus) = self.buses.get(&bus) {
            let source = source::AudioSource::new_spatial(sound_id, position, volume, bus.volume());
            self.sources.push(source);
        }
    }

    pub fn set_master_volume(&mut self, volume: f32) {
        self.master_volume = volume.clamp(0.0, 1.0);
        if let Some(bus) = self.buses.get_mut(&AudioBusType::Master) {
            bus.set_volume(self.master_volume);
        }
    }

    pub fn set_bus_volume(&mut self, bus_type: AudioBusType, volume: f32) {
        if let Some(bus) = self.buses.get_mut(&bus_type) {
            bus.set_volume(volume.clamp(0.0, 1.0));
        }
    }

    pub fn get_bus_volume(&self, bus_type: AudioBusType) -> f32 {
        self.buses.get(&bus_type).map(|b| b.volume()).unwrap_or(0.0)
    }

    pub fn active_source_count(&self) -> usize {
        self.sources.len()
    }

    pub fn set_enabled(&mut self, enabled: bool) {
        self.enabled = enabled;
    }

    pub fn listener(&self) -> &listener::AudioListener {
        &self.listener
    }

    pub fn listener_mut(&mut self) -> &mut listener::AudioListener {
        &mut self.listener
    }
}

impl Default for AudioEngine {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cgmath::Vector3;
    use crate::network::packet::AudioTriggerType;

    #[test]
    fn test_audio_engine_creation() {
        let engine = AudioEngine::new();
        assert_eq!(engine.active_source_count(), 0);
        assert!(engine.enabled);
    }

    #[test]
    fn test_listener_transform() {
        let mut engine = AudioEngine::new();
        engine.set_listener_transform(
            Vector3::new(0.0, 1.0, 0.0),
            Vector3::new(0.0, 0.0, -1.0),
            Vector3::new(0.0, 1.0, 0.0),
            Vector3::new(0.0, 0.0, 0.0),
        );
        
        let listener = engine.listener();
        assert_eq!(listener.position(), Vector3::new(0.0, 1.0, 0.0));
    }

    #[test]
    fn test_play_trigger() {
        let mut engine = AudioEngine::new();
        engine.play_trigger(AudioTriggerType::ExplosionBlast, Vector3::new(10.0, 0.0, 0.0), 1.0);
        assert_eq!(engine.active_source_count(), 1);
    }

    #[test]
    fn test_volume_control() {
        let mut engine = AudioEngine::new();
        engine.set_master_volume(0.5);
        assert_eq!(engine.get_bus_volume(AudioBusType::Master), 0.5);
        
        engine.set_bus_volume(AudioBusType::Explosions, 0.8);
        assert_eq!(engine.get_bus_volume(AudioBusType::Explosions), 0.8);
    }
}