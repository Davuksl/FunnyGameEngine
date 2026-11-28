//! Sound trigger system
//! High-level API for triggering physics impacts, crate destruction, bottle leaks, and explosions

use cgmath::Vector3;
use crate::audio::{AudioEngine, AudioBusType};
use crate::audio::source::{AudioSource, SourceType, SourcePool};
use crate::network::packet::AudioTriggerType;
use crate::audio::config::*;

/// Sound trigger definitions
#[derive(Debug, Clone)]
pub struct SoundTrigger {
    pub id: String,
    pub trigger_type: AudioTriggerType,
    pub sound_variants: Vec<String>, // Multiple variants for variation
    pub min_volume: f32,
    pub max_volume: f32,
    pub min_pitch: f32,
    pub max_pitch: f32,
    pub spatial: bool,
    pub min_distance: f32,
    pub max_distance: f32,
    pub cooldown: f32, // Minimum time between triggers
    last_triggered: f32,
}

impl SoundTrigger {
    pub fn new(trigger_type: AudioTriggerType) -> Self {
        let (id, variants, min_vol, max_vol, min_pitch, max_pitch, cooldown) = match trigger_type {
            AudioTriggerType::PhysicsImpact => (
                "physics_impact",
                vec!["impact_light".to_string(), "impact_medium".to_string(), "impact_heavy".to_string()],
                0.3, 0.8, 0.8, 1.2, 0.05
            ),
            AudioTriggerType::CrateDestruction => (
                "crate_destruction",
                vec!["crate_break_1".to_string(), "crate_break_2".to_string(), "crate_break_3".to_string()],
                0.7, 1.0, 0.9, 1.1, 0.1
            ),
            AudioTriggerType::BottleLeakDrip => (
                "bottle_leak",
                vec!["drip_1".to_string(), "drip_2".to_string(), "drip_3".to_string()],
                0.2, 0.5, 0.9, 1.1, 0.2
            ),
            AudioTriggerType::ExplosionBlast => (
                "explosion",
                vec!["explosion_1".to_string(), "explosion_2".to_string()],
                1.0, 1.0, 0.8, 1.0, 0.5
            ),
        };

        Self {
            id: id.to_string(),
            trigger_type,
            sound_variants: variants,
            min_volume: min_vol,
            max_volume: max_vol,
            min_pitch: min_pitch,
            max_pitch: max_pitch,
            spatial: true,
            min_distance: REFERENCE_DISTANCE,
            max_distance: MAX_DISTANCE,
            cooldown,
            last_triggered: -1000.0,
        }
    }

    /// Check if trigger can fire (cooldown)
    pub fn can_trigger(&self, current_time: f32) -> bool {
        current_time - self.last_triggered >= self.cooldown
    }

    /// Mark as triggered
    pub fn trigger(&mut self, current_time: f32) {
        self.last_triggered = current_time;
    }

    /// Get random variant
    pub fn random_variant(&self) -> &str {
        let idx = fastrand::usize(..self.sound_variants.len());
        &self.sound_variants[idx]
    }

    /// Get random volume
    pub fn random_volume(&self) -> f32 {
        fastrand::f32() * (self.max_volume - self.min_volume) + self.min_volume
    }

    /// Get random pitch
    pub fn random_pitch(&self) -> f32 {
        fastrand::f32() * (self.max_pitch - self.min_pitch) + self.min_pitch
    }
}

/// Trigger manager for handling all sound triggers
pub struct TriggerManager {
    triggers: std::collections::HashMap<AudioTriggerType, SoundTrigger>,
    source_pool: SourcePool,
    current_time: f32,
}

impl TriggerManager {
    pub fn new(max_sources: usize) -> Self {
        let mut triggers = std::collections::HashMap::new();
        triggers.insert(AudioTriggerType::PhysicsImpact, SoundTrigger::new(AudioTriggerType::PhysicsImpact));
        triggers.insert(AudioTriggerType::CrateDestruction, SoundTrigger::new(AudioTriggerType::CrateDestruction));
        triggers.insert(AudioTriggerType::BottleLeakDrip, SoundTrigger::new(AudioTriggerType::BottleLeakDrip));
        triggers.insert(AudioTriggerType::ExplosionBlast, SoundTrigger::new(AudioTriggerType::ExplosionBlast));

        Self {
            triggers,
            source_pool: SourcePool::new(max_sources),
            current_time: 0.0,
        }
    }

    pub fn update(&mut self, dt: f32) {
        self.current_time += dt;
        self.source_pool.update_all(dt, &crate::audio::listener::AudioListener::new());
    }

    /// Trigger a physics impact sound
    pub fn trigger_physics_impact(
        &mut self,
        position: Vector3<f32>,
        impact_velocity: f32,
        material: ImpactMaterial,
    ) -> Option<&mut AudioSource> {
        let bus_volume = self.get_bus_volume(AudioTriggerType::PhysicsImpact);
        let trigger = self.triggers.get_mut(&AudioTriggerType::PhysicsImpact)?;
        
        if !trigger.can_trigger(self.current_time) {
            return None;
        }

        // Volume based on impact velocity
        let velocity_factor = (impact_velocity / 20.0).clamp(0.0, 1.0);
        let volume = trigger.random_volume() * velocity_factor;
        
        // Material affects pitch
        let pitch = trigger.random_pitch() * material.pitch_modifier();
        
        trigger.trigger(self.current_time);
        
        let source = self.source_pool.acquire_spatial(
            trigger.random_variant(),
            position,
            volume,
            bus_volume,
        )?;
        
        source.set_pitch(pitch);
        
        // Heavier impacts have larger max distance
        let max_dist = REFERENCE_DISTANCE + velocity_factor * 50.0;
        source.spatial.max_distance = max_dist.min(MAX_DISTANCE);
        
        Some(source)
    }

    /// Trigger crate destruction sound
    pub fn trigger_crate_destruction(
        &mut self,
        position: Vector3<f32>,
        crate_size: CrateSize,
    ) -> Option<&mut AudioSource> {
        let bus_volume = self.get_bus_volume(AudioTriggerType::CrateDestruction);
        let trigger = self.triggers.get_mut(&AudioTriggerType::CrateDestruction)?;
        
        if !trigger.can_trigger(self.current_time) {
            return None;
        }

        let volume = trigger.random_volume() * crate_size.volume_modifier();
        let pitch = trigger.random_pitch() * crate_size.pitch_modifier();
        
        trigger.trigger(self.current_time);
        
        let source = self.source_pool.acquire_spatial(
            trigger.random_variant(),
            position,
            volume,
            bus_volume,
        )?;
        
        source.set_pitch(pitch);
        
        // Larger crates have larger max distance
        let max_dist = REFERENCE_DISTANCE + crate_size.distance_modifier() * 30.0;
        source.spatial.max_distance = max_dist.min(MAX_DISTANCE);
        
        Some(source)
    }

    /// Trigger bottle leak drip sound
    pub fn trigger_bottle_leak(
        &mut self,
        position: Vector3<f32>,
        liquid_level: f32,
    ) -> Option<&mut AudioSource> {
        let bus_volume = self.get_bus_volume(AudioTriggerType::BottleLeakDrip);
        let trigger = self.triggers.get_mut(&AudioTriggerType::BottleLeakDrip)?;
        
        if !trigger.can_trigger(self.current_time) {
            return None;
        }

        // Volume based on liquid level (more liquid = louder drips)
        let level_factor = liquid_level.clamp(0.0, 1.0);
        let volume = trigger.random_volume() * (0.3 + 0.7 * level_factor);
        let pitch = trigger.random_pitch();
        
        trigger.trigger(self.current_time);
        
        let source = self.source_pool.acquire_spatial(
            trigger.random_variant(),
            position,
            volume,
            bus_volume,
        )?;
        
        source.set_pitch(pitch);
        
        // Drips don't travel far
        source.spatial.max_distance = 10.0;
        
        Some(source)
    }

    /// Trigger explosion sound
    pub fn trigger_explosion(
        &mut self,
        position: Vector3<f32>,
        magnitude: f32,
    ) -> Option<&mut AudioSource> {
        let bus_volume = self.get_bus_volume(AudioTriggerType::ExplosionBlast);
        let trigger = self.triggers.get_mut(&AudioTriggerType::ExplosionBlast)?;
        
        if !trigger.can_trigger(self.current_time) {
            return None;
        }

        let volume = trigger.random_volume() * magnitude.clamp(0.5, 2.0);
        let pitch = trigger.random_pitch() * (1.0 / magnitude.sqrt().clamp(0.5, 1.5));
        
        trigger.trigger(self.current_time);
        
        let source = self.source_pool.acquire_spatial(
            trigger.random_variant(),
            position,
            volume,
            bus_volume,
        )?;
        
        source.set_pitch(pitch);
        
        // Explosions travel far
        let max_dist = 50.0 * magnitude.clamp(0.5, 3.0);
        source.spatial.max_distance = max_dist.min(MAX_DISTANCE);
        source.set_priority(200); // High priority
        
        Some(source)
    }

    /// Generic trigger by type
    pub fn trigger(&mut self, trigger_type: AudioTriggerType, position: Vector3<f32>, intensity: f32) -> Option<&mut AudioSource> {
        match trigger_type {
            AudioTriggerType::PhysicsImpact => {
                self.trigger_physics_impact(position, intensity * 10.0, ImpactMaterial::Default)
            }
            AudioTriggerType::CrateDestruction => {
                self.trigger_crate_destruction(position, CrateSize::Medium)
            }
            AudioTriggerType::BottleLeakDrip => {
                self.trigger_bottle_leak(position, intensity)
            }
            AudioTriggerType::ExplosionBlast => {
                self.trigger_explosion(position, intensity)
            }
        }
    }

    fn get_bus_volume(&self, trigger_type: AudioTriggerType) -> f32 {
        match trigger_type {
            AudioTriggerType::PhysicsImpact => 0.8,
            AudioTriggerType::CrateDestruction => 1.0,
            AudioTriggerType::BottleLeakDrip => 0.6,
            AudioTriggerType::ExplosionBlast => 1.0,
        }
    }

    pub fn active_source_count(&self) -> usize {
        self.source_pool.active_count()
    }

    pub fn source_pool(&mut self) -> &mut SourcePool {
        &mut self.source_pool
    }
}

/// Impact material types
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ImpactMaterial {
    Default,
    Wood,
    Metal,
    Concrete,
    Glass,
    Flesh,
    Liquid,
}

impl ImpactMaterial {
    pub fn pitch_modifier(&self) -> f32 {
        match self {
            ImpactMaterial::Default => 1.0,
            ImpactMaterial::Wood => 0.9,
            ImpactMaterial::Metal => 1.3,
            ImpactMaterial::Concrete => 0.8,
            ImpactMaterial::Glass => 1.5,
            ImpactMaterial::Flesh => 0.7,
            ImpactMaterial::Liquid => 1.1,
        }
    }
}

/// Crate size categories
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum CrateSize {
    Small,
    Medium,
    Large,
    Massive,
}

impl CrateSize {
    pub fn volume_modifier(&self) -> f32 {
        match self {
            CrateSize::Small => 0.7,
            CrateSize::Medium => 1.0,
            CrateSize::Large => 1.3,
            CrateSize::Massive => 1.5,
        }
    }

    pub fn pitch_modifier(&self) -> f32 {
        match self {
            CrateSize::Small => 1.2,
            CrateSize::Medium => 1.0,
            CrateSize::Large => 0.8,
            CrateSize::Massive => 0.6,
        }
    }

    pub fn distance_modifier(&self) -> f32 {
        match self {
            CrateSize::Small => 0.5,
            CrateSize::Medium => 1.0,
            CrateSize::Large => 1.5,
            CrateSize::Massive => 2.0,
        }
    }
}

/// Audio trigger component for ECS integration
#[derive(Debug, Clone)]
pub struct AudioTriggerComponent {
    pub triggers: Vec<AudioTriggerType>,
    pub auto_trigger: bool,
    pub last_trigger_time: f32,
}

impl AudioTriggerComponent {
    pub fn new(triggers: Vec<AudioTriggerType>) -> Self {
        Self {
            triggers,
            auto_trigger: false,
            last_trigger_time: 0.0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cgmath::Vector3;

    #[test]
    fn test_trigger_creation() {
        let trigger = SoundTrigger::new(AudioTriggerType::PhysicsImpact);
        assert_eq!(trigger.trigger_type, AudioTriggerType::PhysicsImpact);
        assert!(!trigger.sound_variants.is_empty());
    }

    #[test]
    fn test_trigger_cooldown() {
        let mut trigger = SoundTrigger::new(AudioTriggerType::PhysicsImpact);
        trigger.cooldown = 0.1;
        
        assert!(trigger.can_trigger(0.0));
        trigger.trigger(0.0);
        assert!(!trigger.can_trigger(0.05));
        assert!(trigger.can_trigger(0.15));
    }

    #[test]
    fn test_trigger_manager() {
        let mut manager = TriggerManager::new(100);
        
        let source = manager.trigger_physics_impact(
            Vector3::new(0.0, 0.0, 0.0),
            10.0,
            ImpactMaterial::Wood,
        );
        assert!(source.is_some());
        assert_eq!(manager.active_source_count(), 1);
    }

    #[test]
    fn test_crate_destruction() {
        let mut manager = TriggerManager::new(100);
        
        let source = manager.trigger_crate_destruction(
            Vector3::new(5.0, 0.0, 0.0),
            CrateSize::Large,
        );
        assert!(source.is_some());
    }

    #[test]
    fn test_bottle_leak() {
        let mut manager = TriggerManager::new(100);
        
        let source = manager.trigger_bottle_leak(
            Vector3::new(0.0, 1.0, 0.0),
            0.8,
        );
        assert!(source.is_some());
    }

    #[test]
    fn test_explosion() {
        let mut manager = TriggerManager::new(100);
        
        let source = manager.trigger_explosion(
            Vector3::new(10.0, 0.0, 0.0),
            2.0,
        );
        assert!(source.is_some());
        let src = source.unwrap();
        assert_eq!(src.priority, 200);
    }

    #[test]
    fn test_material_modifiers() {
        assert_eq!(ImpactMaterial::Metal.pitch_modifier(), 1.3);
        assert_eq!(ImpactMaterial::Glass.pitch_modifier(), 1.5);
        assert_eq!(ImpactMaterial::Flesh.pitch_modifier(), 0.7);
    }

    #[test]
    fn test_crate_size_modifiers() {
        assert_eq!(CrateSize::Small.volume_modifier(), 0.7);
        assert_eq!(CrateSize::Massive.volume_modifier(), 1.5);
        assert_eq!(CrateSize::Small.pitch_modifier(), 1.2);
        assert_eq!(CrateSize::Massive.pitch_modifier(), 0.6);
    }
}