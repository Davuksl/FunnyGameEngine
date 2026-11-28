//! Bandwidth management and adaptive quality
//! Implements dynamic bitrate adjustment based on network conditions

use std::collections::VecDeque;
use crate::network::config::*;

/// Bandwidth tracker for adaptive quality
pub struct BandwidthManager {
    /// Recent bandwidth samples (bytes per second)
    samples: VecDeque<BandwidthSample>,
    /// Maximum samples to keep
    max_samples: usize,
    /// Current estimated bandwidth (Bps)
    estimated_bandwidth: f32,
    /// Target bandwidth usage ratio (0.0-1.0)
    target_usage: f32,
    /// Quality levels
    quality_levels: Vec<QualityLevel>,
    /// Current quality level index
    current_quality: usize,
    /// Last quality change time
    last_quality_change: u64,
    /// Minimum time between quality changes (ms)
    quality_change_cooldown: u64,
}

/// Single bandwidth measurement sample
#[derive(Debug, Clone, Copy)]
pub struct BandwidthSample {
    pub timestamp: u64,
    pub bytes_sent: u64,
    pub bytes_received: u64,
    pub rtt: f32,
    pub packet_loss: f32,
}

/// Quality level configuration
#[derive(Debug, Clone, Copy)]
pub struct QualityLevel {
    pub name: &'static str,
    pub max_entities: usize,
    pub update_rate_hz: f32,
    pub position_precision: f32,  // Quantization factor
    pub enable_audio: bool,
    pub audio_bitrate: u32,       // kbps
    pub enable_interpolation: bool,
    pub max_packet_size: usize,
}

impl Default for QualityLevel {
    fn default() -> Self {
        Self {
            name: "Medium",
            max_entities: 128,
            update_rate_hz: 30.0,
            position_precision: 100.0,
            enable_audio: true,
            audio_bitrate: 64,
            enable_interpolation: true,
            max_packet_size: 1200,
        }
    }
}

impl BandwidthManager {
    pub fn new() -> Self {
        let quality_levels = vec![
            QualityLevel {
                name: "Ultra Low",
                max_entities: 16,
                update_rate_hz: 10.0,
                position_precision: 10.0,
                enable_audio: false,
                audio_bitrate: 0,
                enable_interpolation: false,
                max_packet_size: 500,
            },
            QualityLevel {
                name: "Low",
                max_entities: 32,
                update_rate_hz: 15.0,
                position_precision: 50.0,
                enable_audio: true,
                audio_bitrate: 16,
                enable_interpolation: true,
                max_packet_size: 800,
            },
            QualityLevel {
                name: "Medium",
                max_entities: 64,
                update_rate_hz: 30.0,
                position_precision: 100.0,
                enable_audio: true,
                audio_bitrate: 32,
                enable_interpolation: true,
                max_packet_size: 1200,
            },
            QualityLevel {
                name: "High",
                max_entities: 128,
                update_rate_hz: 60.0,
                position_precision: 1000.0,
                enable_audio: true,
                audio_bitrate: 64,
                enable_interpolation: true,
                max_packet_size: 1400,
            },
            QualityLevel {
                name: "Ultra",
                max_entities: 256,
                update_rate_hz: 60.0,
                position_precision: 10000.0,
                enable_audio: true,
                audio_bitrate: 128,
                enable_interpolation: true,
                max_packet_size: 1400,
            },
        ];

        Self {
            samples: VecDeque::with_capacity(60),
            max_samples: 60,
            estimated_bandwidth: 1_000_000.0, // 1 MB/s default
            target_usage: 0.7,
            quality_levels,
            current_quality: 2, // Medium
            last_quality_change: 0,
            quality_change_cooldown: 5000, // 5 seconds
        }
    }

    /// Record a bandwidth sample
    pub fn record_sample(&mut self, bytes_sent: u64, bytes_received: u64, rtt: f32, packet_loss: f32) {
        let now = current_timestamp();
        let sample = BandwidthSample {
            timestamp: now,
            bytes_sent,
            bytes_received,
            rtt,
            packet_loss,
        };
        
        self.samples.push_back(sample);
        if self.samples.len() > self.max_samples {
            self.samples.pop_front();
        }
        
        self.update_estimate();
    }

    /// Update bandwidth estimate from samples
    fn update_estimate(&mut self) {
        if self.samples.len() < 2 {
            return;
        }
        
        let now = current_timestamp();
        let window_start = now.saturating_sub(5000); // 5 second window
        
        let recent: Vec<_> = self.samples.iter()
            .filter(|s| s.timestamp >= window_start)
            .collect();
        
        if recent.len() < 2 {
            return;
        }
        
        let time_span = recent.last().unwrap().timestamp - recent.first().unwrap().timestamp;
        if time_span == 0 {
            return;
        }
        
        let total_bytes: u64 = recent.iter().map(|s| s.bytes_sent + s.bytes_received).sum();
        self.estimated_bandwidth = (total_bytes as f32 * 1000.0) / time_span as f32;
    }

    /// Get current quality level
    pub fn current_quality(&self) -> &QualityLevel {
        &self.quality_levels[self.current_quality]
    }

    /// Get current quality level index
    pub fn current_quality_index(&self) -> usize {
        self.current_quality
    }

    /// Adapt quality based on network conditions
    pub fn adapt_quality(&mut self, current_rtt: f32, current_packet_loss: f32) {
        let now = current_timestamp();
        
        // Check cooldown
        if now - self.last_quality_change < self.quality_change_cooldown {
            return;
        }
        
        let quality = &self.quality_levels[self.current_quality];
        let target_bandwidth = self.estimated_bandwidth * self.target_usage;
        
        // Calculate required bandwidth for current quality
        let required = self.estimate_required_bandwidth(quality);
        
        // Also consider RTT and packet loss
        let rtt_penalty = (current_rtt / 100.0).min(1.0); // 100ms = full penalty
        let loss_penalty = current_packet_loss * 2.0; // 50% loss = full penalty
        
        let effective_bandwidth = target_bandwidth * (1.0 - rtt_penalty * 0.5 - loss_penalty * 0.5);
        
        // Decide quality change
        if effective_bandwidth < required * 0.7 && self.current_quality > 0 {
            // Downgrade
            self.current_quality -= 1;
            self.last_quality_change = now;
        } else if effective_bandwidth > required * 1.5 && self.current_quality < self.quality_levels.len() - 1 {
            // Upgrade
            self.current_quality += 1;
            self.last_quality_change = now;
        }
    }

    /// Estimate required bandwidth for a quality level
    fn estimate_required_bandwidth(&self, quality: &QualityLevel) -> f32 {
        // Rough estimate: entities * update_rate * packet_size
        let entity_bandwidth = quality.max_entities as f32 * quality.update_rate_hz * quality.max_packet_size as f32;
        let audio_bandwidth = if quality.enable_audio { quality.audio_bitrate as f32 * 125.0 } else { 0.0 }; // kbps to Bps
        entity_bandwidth + audio_bandwidth
    }

    /// Get estimated bandwidth (Bps)
    pub fn estimated_bandwidth(&self) -> f32 {
        self.estimated_bandwidth
    }

    /// Get recent packet loss average
    pub fn avg_packet_loss(&self) -> f32 {
        if self.samples.is_empty() {
            return 0.0;
        }
        let sum: f32 = self.samples.iter().map(|s| s.packet_loss).sum();
        sum / self.samples.len() as f32
    }

    /// Get recent RTT average
    pub fn avg_rtt(&self) -> f32 {
        if self.samples.is_empty() {
            return 0.0;
        }
        let sum: f32 = self.samples.iter().map(|s| s.rtt).sum();
        sum / self.samples.len() as f32
    }

    /// Set target bandwidth usage
    pub fn set_target_usage(&mut self, usage: f32) {
        self.target_usage = usage.clamp(0.1, 0.95);
    }

    /// Force quality level
    pub fn force_quality(&mut self, level: usize) {
        if level < self.quality_levels.len() {
            self.current_quality = level;
            self.last_quality_change = current_timestamp();
        }
    }
}

impl Default for BandwidthManager {
    fn default() -> Self {
        Self::new()
    }
}

/// Network statistics for monitoring
#[derive(Debug, Clone, Default)]
pub struct NetworkStats {
    pub bytes_sent: u64,
    pub bytes_received: u64,
    pub packets_sent: u64,
    pub packets_received: u64,
    pub packets_lost: u64,
    pub packets_resent: u64,
    pub current_rtt: f32,
    pub avg_rtt: f32,
    pub packet_loss: f32,
    pub estimated_bandwidth: f32,
    pub quality_level: usize,
}

impl NetworkStats {
    pub fn packet_loss_rate(&self) -> f32 {
        if self.packets_sent == 0 {
            0.0
        } else {
            self.packets_lost as f32 / self.packets_sent as f32
        }
    }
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

    #[test]
    fn test_bandwidth_manager() {
        let mut mgr = BandwidthManager::new();
        
        // Record some samples
        mgr.record_sample(1000, 500, 50.0, 0.01);
        mgr.record_sample(2000, 1000, 45.0, 0.02);
        
        assert!(mgr.estimated_bandwidth() > 0.0);
        assert_eq!(mgr.current_quality_index(), 2); // Medium
    }

    #[test]
    fn test_quality_levels() {
        let mgr = BandwidthManager::new();
        
        assert_eq!(mgr.quality_levels[0].name, "Ultra Low");
        assert_eq!(mgr.quality_levels[1].name, "Low");
        assert_eq!(mgr.quality_levels[2].name, "Medium");
        assert_eq!(mgr.quality_levels[3].name, "High");
        assert_eq!(mgr.quality_levels[4].name, "Ultra");
        
        // Higher quality = more entities
        assert!(mgr.quality_levels[4].max_entities > mgr.quality_levels[0].max_entities);
    }

    #[test]
    fn test_adapt_quality_downgrade() {
        let mut mgr = BandwidthManager::new();
        mgr.current_quality = 4; // Ultra
        mgr.last_quality_change = 0;
        
        // Very low bandwidth
        mgr.estimated_bandwidth = 10_000.0; // 10 KB/s
        mgr.adapt_quality(200.0, 0.5); // High RTT, high loss
        
        // Should downgrade
        assert!(mgr.current_quality < 4);
    }

    #[test]
    fn test_adapt_quality_upgrade() {
        let mut mgr = BandwidthManager::new();
        mgr.current_quality = 0; // Ultra Low
        mgr.last_quality_change = 0;
        
        // High bandwidth
        mgr.estimated_bandwidth = 10_000_000.0; // 10 MB/s
        mgr.adapt_quality(20.0, 0.0); // Low RTT, no loss
        
        // Should upgrade
        assert!(mgr.current_quality > 0);
    }

    #[test]
    fn test_network_stats() {
        let mut stats = NetworkStats::default();
        stats.packets_sent = 100;
        stats.packets_lost = 5;
        
        assert!((stats.packet_loss_rate() - 0.05).abs() < 0.001);
    }
}