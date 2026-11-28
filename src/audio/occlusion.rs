//! Audio occlusion and obstruction system
//! Implements raycast-based occlusion detection for realistic audio obstruction

use cgmath::{Vector3, InnerSpace, MetricSpace, Zero};
use crate::audio::config::*;

/// Occlusion result for a source-listener pair
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OcclusionResult {
    pub occlusion_factor: f32,      // 0.0 = no occlusion, 1.0 = fully occluded
    pub obstruction_factor: f32,    // 0.0 = no obstruction, 1.0 = fully obstructed
    pub occlusion_type: OcclusionType,
}

/// Types of occlusion
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OcclusionType {
    None,
    Partial,    // Some obstruction (e.g., fence, thin wall)
    Full,       // Complete block (e.g., thick wall, building)
}

/// Material properties for occlusion calculations
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OcclusionMaterial {
    pub name: &'static str,
    pub occlusion_amount: f32,      // 0.0 to 1.0
    pub low_freq_transmission: f32, // Low frequencies pass through better
    pub high_freq_transmission: f32, // High frequencies are absorbed more
}

impl OcclusionMaterial {
    pub const NONE: Self = Self { name: "none", occlusion_amount: 0.0, low_freq_transmission: 1.0, high_freq_transmission: 1.0 };
    pub const AIR: Self = Self { name: "air", occlusion_amount: 0.0, low_freq_transmission: 1.0, high_freq_transmission: 1.0 };
    pub const WOOD: Self = Self { name: "wood", occlusion_amount: 0.4, low_freq_transmission: 0.7, high_freq_transmission: 0.3 };
    pub const CONCRETE: Self = Self { name: "concrete", occlusion_amount: 0.9, low_freq_transmission: 0.3, high_freq_transmission: 0.05 };
    pub const METAL: Self = Self { name: "metal", occlusion_amount: 0.8, low_freq_transmission: 0.2, high_freq_transmission: 0.02 };
    pub const GLASS: Self = Self { name: "glass", occlusion_amount: 0.3, low_freq_transmission: 0.6, high_freq_transmission: 0.4 };
    pub const WATER: Self = Self { name: "water", occlusion_amount: 0.6, low_freq_transmission: 0.8, high_freq_transmission: 0.2 };
    pub const FOLIAGE: Self = Self { name: "foliage", occlusion_amount: 0.2, low_freq_transmission: 0.9, high_freq_transmission: 0.5 };
}

/// Raycast hit for occlusion testing
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OcclusionHit {
    pub point: Vector3<f32>,
    pub normal: Vector3<f32>,
    pub distance: f32,
    pub material: OcclusionMaterial,
}

/// Simplified raycast for occlusion (in real engine, this would use physics engine)
pub fn raycast_occlusion(
    source_pos: Vector3<f32>,
    listener_pos: Vector3<f32>,
    obstacles: &[OcclusionObstacle],
) -> Vec<OcclusionHit> {
    let mut hits = Vec::new();
    let direction = listener_pos - source_pos;
    let distance = direction.magnitude();
    
    if distance < 0.001 {
        return hits;
    }
    
    let ray_dir = direction / distance;
    
    for obstacle in obstacles {
        if let Some(hit) = raycast_aabb(source_pos, ray_dir, distance, obstacle) {
            hits.push(hit);
        }
    }
    
    // Sort by distance
    hits.sort_by(|a, b| a.distance.partial_cmp(&b.distance).unwrap());
    hits
}

/// Simple AABB raycast
fn raycast_aabb(
    ray_origin: Vector3<f32>,
    ray_dir: Vector3<f32>,
    max_distance: f32,
    obstacle: &OcclusionObstacle,
) -> Option<OcclusionHit> {
    let min = obstacle.center - obstacle.half_extents;
    let max = obstacle.center + obstacle.half_extents;
    
    let inv_dir = Vector3::new(
        1.0 / ray_dir.x,
        1.0 / ray_dir.y,
        1.0 / ray_dir.z,
    );
    
    let t1 = Vector3::new(
        (min.x - ray_origin.x) * inv_dir.x,
        (min.y - ray_origin.y) * inv_dir.y,
        (min.z - ray_origin.z) * inv_dir.z,
    );
    let t2 = Vector3::new(
        (max.x - ray_origin.x) * inv_dir.x,
        (max.y - ray_origin.y) * inv_dir.y,
        (max.z - ray_origin.z) * inv_dir.z,
    );
    
    let t_min = Vector3::new(t1.x.min(t2.x), t1.y.min(t2.y), t1.z.min(t2.z));
    let t_max = Vector3::new(t1.x.max(t2.x), t1.y.max(t2.y), t1.z.max(t2.z));
    
    let t_enter = t_min.x.max(t_min.y).max(t_min.z);
    let t_exit = t_max.x.min(t_max.y).min(t_max.z);
    
    if t_enter <= t_exit && t_exit >= 0.0 && t_enter <= max_distance {
        let hit_dist = t_enter.max(0.0);
        let hit_point = ray_origin + ray_dir * hit_dist;
        
        // Calculate normal (simplified)
        let normal = if (hit_point.x - min.x).abs() < 0.001 { Vector3::new(-1.0, 0.0, 0.0) }
        else if (hit_point.x - max.x).abs() < 0.001 { Vector3::new(1.0, 0.0, 0.0) }
        else if (hit_point.y - min.y).abs() < 0.001 { Vector3::new(0.0, -1.0, 0.0) }
        else if (hit_point.y - max.y).abs() < 0.001 { Vector3::new(0.0, 1.0, 0.0) }
        else if (hit_point.z - min.z).abs() < 0.001 { Vector3::new(0.0, 0.0, -1.0) }
        else { Vector3::new(0.0, 0.0, 1.0) };
        
        Some(OcclusionHit {
            point: hit_point,
            normal,
            distance: hit_dist,
            material: obstacle.material,
        })
    } else {
        None
    }
}

/// Occlusion obstacle (simplified AABB)
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OcclusionObstacle {
    pub center: Vector3<f32>,
    pub half_extents: Vector3<f32>,
    pub material: OcclusionMaterial,
}

/// Calculate occlusion factor from raycast hits
pub fn calculate_occlusion(hits: &[OcclusionHit], total_distance: f32) -> OcclusionResult {
    if hits.is_empty() {
        return OcclusionResult {
            occlusion_factor: 0.0,
            obstruction_factor: 0.0,
            occlusion_type: OcclusionType::None,
        };
    }
    
    // Combine multiple occlusion hits
    let mut combined_occlusion = 0.0f32;
    let mut combined_obstruction = 0.0f32;
    let mut max_type = OcclusionType::None;
    
    for hit in hits {
        let material_occlusion = hit.material.occlusion_amount;
        
        // Distance factor - closer obstacles block more
        let distance_factor = 1.0 - (hit.distance / total_distance).clamp(0.0, 1.0) * 0.5;
        
        combined_occlusion = 1.0 - (1.0 - combined_occlusion) * (1.0 - material_occlusion * distance_factor);
        
        // Obstruction affects high frequencies more
        let obstruction = (1.0 - hit.material.high_freq_transmission) * distance_factor;
        combined_obstruction = combined_obstruction.max(obstruction);
        
        if material_occlusion > 0.7 {
            max_type = OcclusionType::Full;
        } else if material_occlusion > 0.2 && max_type == OcclusionType::None {
            max_type = OcclusionType::Partial;
        }
    }
    
    OcclusionResult {
        occlusion_factor: combined_occlusion.clamp(0.0, 1.0),
        obstruction_factor: combined_obstruction.clamp(0.0, 1.0),
        occlusion_type: max_type,
    }
}

/// Apply occlusion to spatial gains
pub fn apply_occlusion(
    gains: &mut crate::audio::spatial::SpatialGains,
    occlusion: &OcclusionResult,
    frequency: f32, // Hz
) {
    // Low frequencies diffract around obstacles better
    let freq_factor = if frequency < 500.0 {
        0.3 // Low freq - less occlusion
    } else if frequency < 2000.0 {
        0.6 // Mid freq
    } else {
        1.0 // High freq - full occlusion
    };
    
    let effective_occlusion = occlusion.occlusion_factor * freq_factor;
    let effective_obstruction = occlusion.obstruction_factor * freq_factor;
    
    // Reduce overall gain
    gains.distance_attenuation *= 1.0 - effective_occlusion * 0.8;
    
    // High frequency rolloff (simulated by reducing stereo separation slightly)
    gains.left_gain *= 1.0 - effective_obstruction * 0.5;
    gains.right_gain *= 1.0 - effective_obstruction * 0.5;
    
    // Add some "muffling" by reducing cone gain
    gains.cone_gain *= 1.0 - effective_obstruction * 0.3;
}

/// Simple occlusion cache for performance
pub struct OcclusionCache {
    cache: std::collections::HashMap<(u32, u32), (OcclusionResult, u64)>, // (source, listener) -> (result, frame)
    max_age_frames: u64,
    current_frame: u64,
}

impl OcclusionCache {
    pub fn new(max_age_frames: u64) -> Self {
        Self {
            cache: std::collections::HashMap::new(),
            max_age_frames,
            current_frame: 0,
        }
    }

    pub fn tick(&mut self) {
        self.current_frame += 1;
        if self.current_frame % 60 == 0 {
            // Clean old entries every 60 frames
            self.cache.retain(|_, (_, frame)| self.current_frame - *frame < self.max_age_frames);
        }
    }

    pub fn get(&self, source_id: u32, listener_id: u32) -> Option<OcclusionResult> {
        let key = (source_id.min(listener_id), source_id.max(listener_id));
        self.cache.get(&key).and_then(|(result, frame)| {
            if self.current_frame - frame < self.max_age_frames {
                Some(*result)
            } else {
                None
            }
        })
    }

    pub fn set(&mut self, source_id: u32, listener_id: u32, result: OcclusionResult) {
        let key = (source_id.min(listener_id), source_id.max(listener_id));
        self.cache.insert(key, (result, self.current_frame));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cgmath::Vector3;

    #[test]
    fn test_occlusion_material() {
        assert_eq!(OcclusionMaterial::AIR.occlusion_amount, 0.0);
        assert_eq!(OcclusionMaterial::CONCRETE.occlusion_amount, 0.9);
        assert!(OcclusionMaterial::CONCRETE.low_freq_transmission > OcclusionMaterial::CONCRETE.high_freq_transmission);
    }

    #[test]
    fn test_raycast_aabb() {
        let obstacle = OcclusionObstacle {
            center: Vector3::new(5.0, 0.0, 0.0),
            half_extents: Vector3::new(1.0, 1.0, 1.0),
            material: OcclusionMaterial::CONCRETE,
        };
        
        // Ray from origin towards positive X
        let hit = raycast_aabb(
            Vector3::new(0.0, 0.0, 0.0),
            Vector3::new(1.0, 0.0, 0.0),
            20.0,
            &obstacle,
        );
        
        assert!(hit.is_some());
        let hit = hit.unwrap();
        assert!((hit.distance - 4.0).abs() < 0.01); // Hit at x=4 (5-1)
    }

    #[test]
    fn test_calculate_occlusion() {
        let hits = vec![
            OcclusionHit {
                point: Vector3::new(5.0, 0.0, 0.0),
                normal: Vector3::new(-1.0, 0.0, 0.0),
                distance: 5.0,
                material: OcclusionMaterial::CONCRETE,
            }
        ];
        
        let result = calculate_occlusion(&hits, 20.0);
        assert!(result.occlusion_factor > 0.5);
        assert_eq!(result.occlusion_type, OcclusionType::Full);
    }

    #[test]
    fn test_occlusion_cache() {
        let mut cache = OcclusionCache::new(120);
        
        let result = OcclusionResult {
            occlusion_factor: 0.5,
            obstruction_factor: 0.3,
            occlusion_type: OcclusionType::Partial,
        };
        
        cache.set(1, 2, result);
        let retrieved = cache.get(1, 2);
        assert!(retrieved.is_some());
        assert_eq!(retrieved.unwrap().occlusion_factor, 0.5);
        
        // Symmetry
        let retrieved = cache.get(2, 1);
        assert!(retrieved.is_some());
    }
}