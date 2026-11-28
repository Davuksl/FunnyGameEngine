//! Audio bus/mixer implementation
//! Handles mixing multiple sources, effects sends, and master output

use std::collections::VecDeque;
use crate::audio::source::AudioSource;
use crate::audio::config::*;

/// Audio bus for mixing sources
pub struct AudioBus {
    name: String,
    volume: f32,
    mute: bool,
    solo: bool,
    // Effects sends
    reverb_send: f32,
    delay_send: f32,
    // EQ (3-band)
    low_gain: f32,
    mid_gain: f32,
    high_gain: f32,
    // Compressor
    compressor_threshold: f32,
    compressor_ratio: f32,
    compressor_attack: f32,
    compressor_release: f32,
    // Metering
    peak_level: f32,
    rms_level: f32,
    // Output buffer
    output_buffer: Vec<f32>,
}

impl AudioBus {
    pub fn new(volume: f32) -> Self {
        Self {
            name: String::new(),
            volume: volume.clamp(0.0, 1.0),
            mute: false,
            solo: false,
            reverb_send: 0.0,
            delay_send: 0.0,
            low_gain: 1.0,
            mid_gain: 1.0,
            high_gain: 1.0,
            compressor_threshold: 0.5,
            compressor_ratio: 4.0,
            compressor_attack: 0.01,
            compressor_release: 0.1,
            peak_level: 0.0,
            rms_level: 0.0,
            output_buffer: Vec::new(),
        }
    }

    pub fn set_name(&mut self, name: &str) {
        self.name = name.to_string();
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn volume(&self) -> f32 {
        self.volume
    }

    pub fn set_volume(&mut self, volume: f32) {
        self.volume = volume.clamp(0.0, 1.0);
    }

    pub fn is_muted(&self) -> bool {
        self.mute
    }

    pub fn set_mute(&mut self, mute: bool) {
        self.mute = mute;
    }

    pub fn is_solo(&self) -> bool {
        self.solo
    }

    pub fn set_solo(&mut self, solo: bool) {
        self.solo = solo;
    }

    /// Set reverb send level (0.0 to 1.0)
    pub fn set_reverb_send(&mut self, send: f32) {
        self.reverb_send = send.clamp(0.0, 1.0);
    }

    /// Set delay send level (0.0 to 1.0)
    pub fn set_delay_send(&mut self, send: f32) {
        self.delay_send = send.clamp(0.0, 1.0);
    }

    /// Set EQ gains (linear scale, 1.0 = unity)
    pub fn set_eq(&mut self, low: f32, mid: f32, high: f32) {
        self.low_gain = low.max(0.0);
        self.mid_gain = mid.max(0.0);
        self.high_gain = high.max(0.0);
    }

    /// Set compressor parameters
    pub fn set_compressor(&mut self, threshold: f32, ratio: f32, attack: f32, release: f32) {
        self.compressor_threshold = threshold.clamp(0.0, 1.0);
        self.compressor_ratio = ratio.max(1.0);
        self.compressor_attack = attack.max(0.0);
        self.compressor_release = release.max(0.0);
    }

    /// Mix sources into this bus
    pub fn mix(&mut self, sources: &[AudioSource], buffer_size: usize, sample_rate: u32) {
        if self.mute {
            return;
        }

        // Resize output buffer
        self.output_buffer.resize(buffer_size, 0.0);

        // Mix each source
        for source in sources {
            if source.state != crate::audio::source::SourceState::Playing {
                continue;
            }

            // This is where actual audio mixing would happen
            // For now, we just calculate levels for metering
            let (left_gain, right_gain) = source.output_gains();
            let gain = (left_gain + right_gain) * 0.5 * self.volume;
            
            // Simulate metering
            self.peak_level = self.peak_level.max(gain);
            self.rms_level = (self.rms_level * 0.99 + gain * gain * 0.01).sqrt();
        }

        // Apply compressor to metering (simplified)
        if self.peak_level > self.compressor_threshold {
            let over = self.peak_level - self.compressor_threshold;
            let compressed = over / self.compressor_ratio;
            self.peak_level = self.compressor_threshold + compressed;
        }
    }

    /// Get output buffer
    pub fn output(&self) -> &[f32] {
        &self.output_buffer
    }

    /// Get peak level (0.0 to 1.0)
    pub fn peak_level(&self) -> f32 {
        self.peak_level
    }

    /// Get RMS level (0.0 to 1.0)
    pub fn rms_level(&self) -> f32 {
        self.rms_level
    }

    /// Get reverb send
    pub fn reverb_send(&self) -> f32 {
        self.reverb_send
    }

    /// Get delay send
    pub fn delay_send(&self) -> f32 {
        self.delay_send
    }
}

/// Master bus with final output processing
pub struct MasterBus {
    bus: AudioBus,
    limiter_threshold: f32,
    limiter_release: f32,
    // Dither for bit-depth reduction
    dither_enabled: bool,
    // Sample rate conversion
    sample_rate: u32,
}

impl MasterBus {
    pub fn new(sample_rate: u32) -> Self {
        let mut bus = AudioBus::new(1.0);
        bus.set_name("Master");
        
        Self {
            bus,
            limiter_threshold: 0.95,
            limiter_release: 0.05,
            dither_enabled: true,
            sample_rate,
        }
    }

    pub fn bus(&self) -> &AudioBus {
        &self.bus
    }

    pub fn bus_mut(&mut self) -> &mut AudioBus {
        &mut self.bus
    }

    /// Process final output with limiting and dithering
    pub fn process_output(&mut self, input: &[f32], output: &mut [f32]) {
        let len = input.len().min(output.len());
        
        for i in 0..len {
            let mut sample = input[i];
            
            // Soft limiter
            if sample > self.limiter_threshold {
                sample = self.limiter_threshold + (sample - self.limiter_threshold) * 0.1;
            } else if sample < -self.limiter_threshold {
                sample = -self.limiter_threshold - (-sample - self.limiter_threshold) * 0.1;
            }
            
            // Apply master volume
            sample *= self.bus.volume;
            
            // Dithering (simplified - would use proper TPDF dither in production)
            if self.dither_enabled {
                let dither = (fastrand::f32() - 0.5) * 2.0 * f32::EPSILON;
                sample += dither;
            }
            
            output[i] = sample.clamp(-1.0, 1.0);
        }
    }

    pub fn set_limiter_threshold(&mut self, threshold: f32) {
        self.limiter_threshold = threshold.clamp(0.0, 1.0);
    }

    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }
}

/// Audio mixer managing multiple buses
pub struct AudioMixer {
    buses: std::collections::HashMap<String, AudioBus>,
    master: MasterBus,
    send_buses: Vec<String>, // Bus names for sends
}

impl AudioMixer {
    pub fn new(sample_rate: u32) -> Self {
        let mut buses = std::collections::HashMap::new();
        
        // Create standard buses
        let mut master_bus = AudioBus::new(1.0);
        master_bus.set_name("Master");
        buses.insert("Master".to_string(), master_bus);

        let mut physics_bus = AudioBus::new(0.8);
        physics_bus.set_name("PhysicsImpacts");
        physics_bus.set_reverb_send(0.3);
        buses.insert("PhysicsImpacts".to_string(), physics_bus);

        let mut crate_bus = AudioBus::new(1.0);
        crate_bus.set_name("CrateDestruction");
        crate_bus.set_reverb_send(0.4);
        buses.insert("CrateDestruction".to_string(), crate_bus);

        let mut bottle_bus = AudioBus::new(0.6);
        bottle_bus.set_name("BottleLeaks");
        bottle_bus.set_reverb_send(0.2);
        buses.insert("BottleLeaks".to_string(), bottle_bus);

        let mut explosion_bus = AudioBus::new(1.0);
        explosion_bus.set_name("Explosions");
        explosion_bus.set_reverb_send(0.5);
        buses.insert("Explosions".to_string(), explosion_bus);

        Self {
            buses,
            master: MasterBus::new(sample_rate),
            send_buses: vec!["Reverb".to_string(), "Delay".to_string()],
        }
    }

    pub fn bus(&self, name: &str) -> Option<&AudioBus> {
        self.buses.get(name)
    }

    pub fn bus_mut(&mut self, name: &str) -> Option<&mut AudioBus> {
        self.buses.get_mut(name)
    }

    pub fn master(&self) -> &MasterBus {
        &self.master
    }

    pub fn master_mut(&mut self) -> &mut MasterBus {
        &mut self.master
    }

    /// Mix all buses to master
    pub fn mix_to_master(&mut self, buffer_size: usize) {
        // Clear master output
        self.master.bus_mut().output_buffer.resize(buffer_size, 0.0);
        
        // Sum all non-master buses into master
        for (name, bus) in &self.buses {
            if name != "Master" && !bus.is_muted() {
                // In a real implementation, this would sum audio buffers
                // For now, just update metering
                self.master.bus_mut().peak_level = 
                    self.master.bus_mut().peak_level.max(bus.peak_level());
            }
        }
    }

    /// Get all bus names
    pub fn bus_names(&self) -> Vec<&str> {
        self.buses.keys().map(|s| s.as_str()).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::source::AudioSource;
    use cgmath::Vector3;

    #[test]
    fn test_bus_creation() {
        let bus = AudioBus::new(0.5);
        assert_eq!(bus.volume(), 0.5);
        assert!(!bus.is_muted());
    }

    #[test]
    fn test_bus_volume() {
        let mut bus = AudioBus::new(0.5);
        bus.set_volume(1.5); // Should clamp
        assert_eq!(bus.volume(), 1.0);
        
        bus.set_volume(-0.5); // Should clamp
        assert_eq!(bus.volume(), 0.0);
    }

    #[test]
    fn test_bus_mute_solo() {
        let mut bus = AudioBus::new(1.0);
        assert!(!bus.is_muted());
        assert!(!bus.is_solo());
        
        bus.set_mute(true);
        assert!(bus.is_muted());
        
        bus.set_solo(true);
        assert!(bus.is_solo());
    }

    #[test]
    fn test_master_bus() {
        let master = MasterBus::new(48000);
        assert_eq!(master.sample_rate(), 48000);
        assert_eq!(master.bus().volume(), 1.0);
    }

    #[test]
    fn test_audio_mixer() {
        let mixer = AudioMixer::new(48000);
        let names = mixer.bus_names();
        assert!(names.contains(&"Master"));
        assert!(names.contains(&"PhysicsImpacts"));
        assert!(names.contains(&"CrateDestruction"));
        assert!(names.contains(&"BottleLeaks"));
        assert!(names.contains(&"Explosions"));
    }

    #[test]
    fn test_mixer_bus_access() {
        let mut mixer = AudioMixer::new(48000);
        
        if let Some(bus) = mixer.bus_mut("PhysicsImpacts") {
            bus.set_volume(0.5);
            assert_eq!(bus.volume(), 0.5);
        }
    }
}