//! Reverb zone system for environmental audio
//! Implements spatial reverb zones with smooth transitions

use cgmath::{Vector3, MetricSpace, InnerSpace};
use crate::audio::config::*;

/// Reverb zone definition
#[derive(Debug, Clone)]
pub struct ReverbZone {
    pub id: u32,
    pub center: Vector3<f32>,
    pub radius: f32,
    pub falloff_distance: f32,
    pub reverb_properties: ReverbProperties,
    pub priority: i32,
}

/// Reverb properties (simplified)
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ReverbProperties {
    pub decay_time: f32,        // RT60 in seconds
    pub early_delay: f32,       // Early reflection delay (ms)
    pub late_delay: f32,        // Late reflection delay (ms)
    pub hf_reference: f32,      // High-frequency reference (Hz)
    pub hf_decay_ratio: f32,    // HF decay ratio
    pub diffusion: f32,         // Diffusion (0-1)
    pub density: f32,           // Density (0-1)
    pub wet_level: f32,         // Wet signal level (dB)
    pub dry_level: f32,         // Dry signal level (dB)
}

impl Default for ReverbProperties {
    fn default() -> Self {
        Self {
            decay_time: 1.5,
            early_delay: 15.0,
            late_delay: 30.0,
            hf_reference: 5000.0,
            hf_decay_ratio: 0.5,
            diffusion: 0.8,
            density: 0.7,
            wet_level: -6.0,
            dry_level: 0.0,
        }
    }
}

/// Preset reverb environments
pub mod presets {
    use super::*;

    pub fn small_room() -> ReverbProperties {
        ReverbProperties {
            decay_time: 0.4,
            early_delay: 10.0,
            late_delay: 20.0,
            hf_reference: 8000.0,
            hf_decay_ratio: 0.7,
            diffusion: 0.5,
            density: 0.6,
            wet_level: -12.0,
            dry_level: 0.0,
        }
    }

    pub fn medium_room() -> ReverbProperties {
        ReverbProperties {
            decay_time: 0.8,
            early_delay: 15.0,
            late_delay: 35.0,
            hf_reference: 6000.0,
            hf_decay_ratio: 0.6,
            diffusion: 0.7,
            density: 0.7,
            wet_level: -9.0,
            dry_level: 0.0,
        }
    }

    pub fn large_room() -> ReverbProperties {
        ReverbProperties {
            decay_time: 1.5,
            early_delay: 25.0,
            late_delay: 60.0,
            hf_reference: 5000.0,
            hf_decay_ratio: 0.5,
            diffusion: 0.8,
            density: 0.8,
            wet_level: -6.0,
            dry_level: 0.0,
        }
    }

    pub fn hall() -> ReverbProperties {
        ReverbProperties {
            decay_time: 2.5,
            early_delay: 40.0,
            late_delay: 100.0,
            hf_reference: 4000.0,
            hf_decay_ratio: 0.4,
            diffusion: 0.9,
            density: 0.9,
            wet_level: -3.0,
            dry_level: 0.0,
        }
    }

    pub fn cave() -> ReverbProperties {
        ReverbProperties {
            decay_time: 4.0,
            early_delay: 50.0,
            late_delay: 150.0,
            hf_reference: 3000.0,
            hf_decay_ratio: 0.3,
            diffusion: 0.95,
            density: 0.95,
            wet_level: 0.0,
            dry_level: -6.0,
        }
    }

    pub fn outdoor() -> ReverbProperties {
        ReverbProperties {
            decay_time: 0.2,
            early_delay: 5.0,
            late_delay: 10.0,
            hf_reference: 10000.0,
            hf_decay_ratio: 0.8,
            diffusion: 0.3,
            density: 0.4,
            wet_level: -18.0,
            dry_level: 0.0,
        }
    }
}

/// Reverb zone manager
pub struct ReverbZoneManager {
    zones: Vec<ReverbZone>,
    next_id: u32,
}

impl ReverbZoneManager {
    pub fn new() -> Self {
        Self {
            zones: Vec::new(),
            next_id: 1,
        }
    }

    pub fn add_zone(&mut self, center: Vector3<f32>, radius: f32, properties: ReverbProperties) -> u32 {
        let id = self.next_id;
        self.next_id += 1;
        
        let zone = ReverbZone {
            id,
            center,
            radius,
            falloff_distance: radius * 0.5,
            reverb_properties: properties,
            priority: 0,
        };
        
        self.zones.push(zone);
        id
    }

    pub fn remove_zone(&mut self, id: u32) {
        self.zones.retain(|z| z.id != id);
    }

    pub fn set_zone_priority(&mut self, id: u32, priority: i32) {
        if let Some(zone) = self.zones.iter_mut().find(|z| z.id == id) {
            zone.priority = priority;
        }
    }

    /// Get combined reverb properties at a position
    pub fn get_reverb_at(&self, position: Vector3<f32>) -> Option<ReverbProperties> {
        let mut best_zone: Option<&ReverbZone> = None;
        let mut best_weight = 0.0f32;

        for zone in &self.zones {
            let distance = (position - zone.center).magnitude();
            
            if distance <= zone.radius + zone.falloff_distance {
                let weight = if distance <= zone.radius {
                    1.0
                } else {
                    // Falloff zone
                    1.0 - (distance - zone.radius) / zone.falloff_distance
                };
                
                let effective_weight = weight * (zone.priority as f32 + 1.0);
                
                if effective_weight > best_weight {
                    best_weight = effective_weight;
                    best_zone = Some(zone);
                }
            }
        }

        best_zone.map(|z| z.reverb_properties)
    }

    /// Get reverb send level for a source at position
    pub fn get_reverb_send(&self, position: Vector3<f32>) -> f32 {
        self.get_reverb_send_with_weight(position).0
    }

    /// Get reverb send level with weight for a source at position
    pub fn get_reverb_send_with_weight(&self, position: Vector3<f32>) -> (f32, f32) {
        let mut best_zone: Option<&ReverbZone> = None;
        let mut best_weight = 0.0f32;

        for zone in &self.zones {
            let distance = (position - zone.center).magnitude();
            
            if distance <= zone.radius + zone.falloff_distance {
                let weight = if distance <= zone.radius {
                    1.0
                } else {
                    // Falloff zone
                    1.0 - (distance - zone.radius) / zone.falloff_distance
                };
                
                let effective_weight = weight * (zone.priority as f32 + 1.0);
                
                if effective_weight > best_weight {
                    best_weight = effective_weight;
                    best_zone = Some(zone);
                }
            }
        }

        best_zone.map(|zone| {
            // Convert wet level from dB to linear
            let wet_linear = 10.0f32.powf(zone.reverb_properties.wet_level / 20.0);
            let weight = if best_weight > 0.0 { 
                // Calculate actual weight for this zone
                let distance = (position - zone.center).magnitude();
                if distance <= zone.radius {
                    1.0
                } else {
                    1.0 - (distance - zone.radius) / zone.falloff_distance
                }
            } else {
                0.0
            };
            (wet_linear.clamp(0.0, 1.0) * weight, weight)
        }).unwrap_or((0.0, 0.0))
    }

    /// Get all zones affecting a position (for debugging/visualization)
    pub fn get_active_zones(&self, position: Vector3<f32>) -> Vec<(u32, f32)> {
        let mut active = Vec::new();
        
        for zone in &self.zones {
            let distance = (position - zone.center).magnitude();
            
            if distance <= zone.radius + zone.falloff_distance {
                let weight = if distance <= zone.radius {
                    1.0
                } else {
                    1.0 - (distance - zone.radius) / zone.falloff_distance
                };
                active.push((zone.id, weight));
            }
        }
        
        active.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap());
        active
    }
}

impl Default for ReverbZoneManager {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cgmath::Vector3;

    #[test]
    fn test_reverb_zone_manager() {
        let mut manager = ReverbZoneManager::new();
        
        let id = manager.add_zone(
            Vector3::new(0.0, 0.0, 0.0),
            20.0,
            presets::hall(),
        );
        
        let props = manager.get_reverb_at(Vector3::new(5.0, 0.0, 0.0));
        assert!(props.is_some());
        assert_eq!(props.unwrap().decay_time, 2.5);
        
        // Outside zone
        let props = manager.get_reverb_at(Vector3::new(100.0, 0.0, 0.0));
        assert!(props.is_none());
    }

    #[test]
    fn test_reverb_falloff() {
        let mut manager = ReverbZoneManager::new();
        
        manager.add_zone(
            Vector3::new(0.0, 0.0, 0.0),
            10.0,
            presets::hall(),
        );
        
        // At center - full reverb
        let send = manager.get_reverb_send(Vector3::new(0.0, 0.0, 0.0));
        assert!(send > 0.0);
        
        // At edge (radius) - still full reverb
        let send_edge = manager.get_reverb_send(Vector3::new(10.0, 0.0, 0.0));
        assert_eq!(send_edge, send);
        
        // In falloff zone - reduced
        let send_falloff = manager.get_reverb_send(Vector3::new(12.0, 0.0, 0.0));
        assert!(send_falloff < send);
        
        // Outside falloff - no reverb
        let send_out = manager.get_reverb_send(Vector3::new(25.0, 0.0, 0.0));
        assert_eq!(send_out, 0.0);
    }

    #[test]
    fn test_zone_priority() {
        let mut manager = ReverbZoneManager::new();
        
        // Small room at origin
        let id1 = manager.add_zone(
            Vector3::new(0.0, 0.0, 0.0),
            10.0,
            presets::small_room(),
        );
        
        // Large hall overlapping
        let id2 = manager.add_zone(
            Vector3::new(0.0, 0.0, 0.0),
            20.0,
            presets::hall(),
        );
        
        // Hall has larger radius, should win at edge
        let props = manager.get_reverb_at(Vector3::new(15.0, 0.0, 0.0));
        assert!(props.is_some());
        assert_eq!(props.unwrap().decay_time, 2.5); // Hall
        
        // Give small room higher priority
        manager.set_zone_priority(id1, 10);
        
        // Now small room should win even at center
        let props = manager.get_reverb_at(Vector3::new(0.0, 0.0, 0.0));
        assert!(props.is_some());
        assert_eq!(props.unwrap().decay_time, 0.4); // Small room
    }
}