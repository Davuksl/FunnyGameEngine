//! Audio source implementation
//! Represents a sound emitter with spatial properties, playback state, and effects

use cgmath::{Vector3, InnerSpace};
use crate::audio::spatial::{SpatialParams, SpatialGains};
use crate::audio::listener::AudioListener;
use crate::audio::config::*;
use std::time::Instant;

/// Audio source playback state
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceState {
    Initial,
    Playing,
    Paused,
    Stopped,
}

/// Audio source type
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceType {
    Spatial,    // 3D positioned
    Ambient,    // Non-positional, constant volume
    UI,         // UI sounds, no spatialization
}

/// Audio source
pub struct AudioSource {
    pub id: String,
    pub source_type: SourceType,
    pub state: SourceState,
    pub spatial: SpatialParams,
    pub gain: f32,
    pub pitch: f32,
    pub looping: bool,
    pub start_time: Instant,
    pub pause_time: f32,
    pub duration: f32, // 0.0 = infinite/unknown
    pub spatial_gains: SpatialGains,
    pub reverb_send: f32,
    pub lowpass_frequency: f32,
    pub priority: u8, // For voice stealing
}

impl AudioSource {
    /// Create a new spatial audio source
    pub fn new_spatial(id: &str, position: Vector3<f32>, volume: f32, bus_volume: f32) -> Self {
        Self {
            id: id.to_string(),
            source_type: SourceType::Spatial,
            state: SourceState::Initial,
            spatial: SpatialParams {
                position,
                min_distance: REFERENCE_DISTANCE,
                max_distance: MAX_DISTANCE,
                rolloff_factor: ROLLOFF_FACTOR,
                ..Default::default()
            },
            gain: volume * bus_volume,
            pitch: 1.0,
            looping: false,
            start_time: Instant::now(),
            pause_time: 0.0,
            duration: 0.0,
            spatial_gains: SpatialGains::new(),
            reverb_send: 0.0,
            lowpass_frequency: 20000.0,
            priority: 128,
        }
    }

    /// Create a new ambient (non-spatial) source
    pub fn new_ambient(id: &str, volume: f32) -> Self {
        Self {
            id: id.to_string(),
            source_type: SourceType::Ambient,
            state: SourceState::Initial,
            spatial: SpatialParams::default(),
            gain: volume,
            pitch: 1.0,
            looping: true,
            start_time: Instant::now(),
            pause_time: 0.0,
            duration: 0.0,
            spatial_gains: SpatialGains::new(),
            reverb_send: 0.0,
            lowpass_frequency: 20000.0,
            priority: 64,
        }
    }

    /// Create a new UI source
    pub fn new_ui(id: &str, volume: f32) -> Self {
        Self {
            id: id.to_string(),
            source_type: SourceType::UI,
            state: SourceState::Initial,
            spatial: SpatialParams::default(),
            gain: volume,
            pitch: 1.0,
            looping: false,
            start_time: Instant::now(),
            pause_time: 0.0,
            duration: 0.0,
            spatial_gains: SpatialGains::new(),
            reverb_send: 0.0,
            lowpass_frequency: 20000.0,
            priority: 200,
        }
    }

    /// Start playback
    pub fn play(&mut self) {
        self.state = SourceState::Playing;
        self.start_time = Instant::now();
    }

    /// Pause playback
    pub fn pause(&mut self) {
        if self.state == SourceState::Playing {
            self.state = SourceState::Paused;
            self.pause_time = self.elapsed_time();
        }
    }

    /// Resume playback
    pub fn resume(&mut self) {
        if self.state == SourceState::Paused {
            self.state = SourceState::Playing;
            self.start_time = Instant::now() - std::time::Duration::from_secs_f32(self.pause_time);
        }
    }

    /// Stop playback
    pub fn stop(&mut self) {
        self.state = SourceState::Stopped;
    }

    /// Check if source is stopped
    pub fn is_stopped(&self) -> bool {
        self.state == SourceState::Stopped
    }

    /// Check if source is playing
    pub fn is_playing(&self) -> bool {
        self.state == SourceState::Playing
    }

    /// Get elapsed playback time
    pub fn elapsed_time(&self) -> f32 {
        match self.state {
            SourceState::Playing => {
                self.start_time.elapsed().as_secs_f32() * self.pitch
            }
            SourceState::Paused => self.pause_time,
            _ => 0.0,
        }
    }

    /// Update source (spatial calculations, effects)
    pub fn update(&mut self, dt: f32, listener: &AudioListener) {
        if self.state != SourceState::Playing {
            return;
        }

        // Check if finished (for non-looping sources with known duration)
        if !self.looping && self.duration > 0.0 && self.elapsed_time() >= self.duration {
            self.stop();
            return;
        }

        // Update spatial gains for spatial sources
        if self.source_type == SourceType::Spatial {
            self.spatial_gains = listener.calculate_gains(&self.spatial);
            
            // Calculate reverb send based on distance
            let distance = (self.spatial.position - listener.position()).magnitude();
            self.reverb_send = crate::audio::spatial::calculate_reverb_send(
                distance, 
                self.spatial.max_distance, 
                self.spatial.max_distance * 0.5
            );
        }
    }

    /// Get final left/right gains for output
    pub fn output_gains(&self) -> (f32, f32) {
        match self.source_type {
            SourceType::Spatial => {
                let combined = self.spatial_gains.combined_gain() * self.gain;
                (
                    self.spatial_gains.left_gain * combined,
                    self.spatial_gains.right_gain * combined,
                )
            }
            SourceType::Ambient => (self.gain, self.gain),
            SourceType::UI => (self.gain, self.gain),
        }
    }

    /// Get effective pitch (including Doppler)
    pub fn effective_pitch(&self) -> f32 {
        self.pitch * self.spatial_gains.doppler_factor
    }

    /// Set position (for spatial sources)
    pub fn set_position(&mut self, position: Vector3<f32>) {
        if self.source_type == SourceType::Spatial {
            self.spatial.position = position;
        }
    }

    /// Set velocity (for Doppler)
    pub fn set_velocity(&mut self, velocity: Vector3<f32>) {
        if self.source_type == SourceType::Spatial {
            self.spatial.velocity = velocity;
        }
    }

    /// Set gain
    pub fn set_gain(&mut self, gain: f32) {
        self.gain = gain.clamp(0.0, 1.0);
    }

    /// Set pitch
    pub fn set_pitch(&mut self, pitch: f32) {
        self.pitch = pitch.max(0.1);
    }

    /// Set looping
    pub fn set_looping(&mut self, looping: bool) {
        self.looping = looping;
    }

    /// Set priority (for voice stealing)
    pub fn set_priority(&mut self, priority: u8) {
        self.priority = priority;
    }

    /// Get current position
    pub fn position(&self) -> Vector3<f32> {
        self.spatial.position
    }

    /// Get distance to listener
    pub fn distance_to_listener(&self, listener: &AudioListener) -> f32 {
        (self.spatial.position - listener.position()).magnitude()
    }
}

/// Audio source pool for efficient allocation
pub struct SourcePool {
    sources: Vec<AudioSource>,
    free_indices: Vec<usize>,
    max_sources: usize,
}

impl SourcePool {
    pub fn new(max_sources: usize) -> Self {
        Self {
            sources: Vec::with_capacity(max_sources),
            free_indices: Vec::new(),
            max_sources,
        }
    }

    /// Acquire a source from the pool
    pub fn acquire_spatial(&mut self, id: &str, position: Vector3<f32>, volume: f32, bus_volume: f32) -> Option<&mut AudioSource> {
        let index = if let Some(idx) = self.free_indices.pop() {
            idx
        } else if self.sources.len() < self.max_sources {
            self.sources.len()
        } else {
            // Pool full - steal lowest priority voice
            self.steal_lowest_priority()?
        };

        let source = AudioSource::new_spatial(id, position, volume, bus_volume);
        if index < self.sources.len() {
            self.sources[index] = source;
        } else {
            self.sources.push(source);
        }
        
        self.sources[index].play();
        Some(&mut self.sources[index])
    }

    /// Release a source back to the pool
    pub fn release(&mut self, index: usize) {
        if index < self.sources.len() {
            self.sources[index].stop();
            self.free_indices.push(index);
        }
    }

    /// Get source by index
    pub fn get(&self, index: usize) -> Option<&AudioSource> {
        self.sources.get(index)
    }

    /// Get mutable source by index
    pub fn get_mut(&mut self, index: usize) -> Option<&mut AudioSource> {
        self.sources.get_mut(index)
    }

    /// Update all active sources
    pub fn update_all(&mut self, dt: f32, listener: &AudioListener) {
        for source in &mut self.sources {
            if source.state != SourceState::Stopped {
                source.update(dt, listener);
            }
        }
    }

    /// Get active source count
    pub fn active_count(&self) -> usize {
        self.sources.iter().filter(|s| s.state != SourceState::Stopped).count()
    }

    /// Steal lowest priority voice
    fn steal_lowest_priority(&mut self) -> Option<usize> {
        self.sources.iter()
            .enumerate()
            .filter(|(_, s)| s.state == SourceState::Playing)
            .min_by_key(|(_, s)| s.priority)
            .map(|(i, _)| i)
    }

    /// Iterate over active sources
    pub fn iter_active(&self) -> impl Iterator<Item = &AudioSource> {
        self.sources.iter().filter(|s| s.state != SourceState::Stopped)
    }

    pub fn iter_active_mut(&mut self) -> impl Iterator<Item = &mut AudioSource> {
        self.sources.iter_mut().filter(|s| s.state != SourceState::Stopped)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cgmath::Vector3;
    use crate::audio::listener::AudioListener;

    #[test]
    fn test_source_creation() {
        let source = AudioSource::new_spatial("test", Vector3::new(0.0, 0.0, 0.0), 1.0, 1.0);
        assert_eq!(source.id, "test");
        assert_eq!(source.source_type, SourceType::Spatial);
        assert_eq!(source.state, SourceState::Initial);
    }

    #[test]
    fn test_source_playback() {
        let mut source = AudioSource::new_spatial("test", Vector3::new(0.0, 0.0, 0.0), 1.0, 1.0);
        
        source.play();
        assert!(source.is_playing());
        assert!(!source.is_stopped());
        
        source.pause();
        assert!(!source.is_playing());
        assert!(!source.is_stopped());
        
        source.resume();
        assert!(source.is_playing());
        
        source.stop();
        assert!(source.is_stopped());
    }

    #[test]
    fn test_source_pool() {
        let mut pool = SourcePool::new(10);
        
        let source = pool.acquire_spatial("test1", Vector3::new(0.0, 0.0, 0.0), 1.0, 1.0);
        assert!(source.is_some());
        assert_eq!(pool.active_count(), 1);
        
        let source = pool.acquire_spatial("test2", Vector3::new(1.0, 0.0, 0.0), 1.0, 1.0);
        assert!(source.is_some());
        assert_eq!(pool.active_count(), 2);
    }

    #[test]
    fn test_spatial_gains_update() {
        let mut source = AudioSource::new_spatial("test", Vector3::new(10.0, 0.0, 0.0), 1.0, 1.0);
        source.play();
        
        let mut listener = AudioListener::new();
        listener.set_transform(
            Vector3::new(0.0, 0.0, 0.0),
            Vector3::new(0.0, 0.0, -1.0),
            Vector3::new(0.0, 1.0, 0.0),
            Vector3::new(0.0, 0.0, 0.0),
        );
        
        source.update(0.016, &listener);
        
        let (left, right) = source.output_gains();
        // Source is on the right, so right gain should be higher
        assert!(right > left);
    }

    #[test]
    fn test_ambient_source() {
        let source = AudioSource::new_ambient("ambient", 0.5);
        assert_eq!(source.source_type, SourceType::Ambient);
        assert!(source.looping);
        
        let (left, right) = source.output_gains();
        assert_eq!(left, 0.5);
        assert_eq!(right, 0.5);
    }

    #[test]
    fn test_ui_source() {
        let source = AudioSource::new_ui("click", 1.0);
        assert_eq!(source.source_type, SourceType::UI);
        assert!(!source.looping);
        
        let (left, right) = source.output_gains();
        assert_eq!(left, 1.0);
        assert_eq!(right, 1.0);
    }
}