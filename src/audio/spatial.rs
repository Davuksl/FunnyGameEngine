//! Spatial 3D audio calculations
//! Implements inverse-distance attenuation, stereo panning, Doppler effect, and occlusion

use cgmath::{Vector3, InnerSpace, MetricSpace};
use crate::audio::config::*;

/// Spatial audio parameters for a source
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpatialParams {
    pub position: Vector3<f32>,
    pub velocity: Vector3<f32>,
    pub min_distance: f32,
    pub max_distance: f32,
    pub rolloff_factor: f32,
    pub cone_inner_angle: f32,  // degrees
    pub cone_outer_angle: f32,  // degrees
    pub cone_outer_gain: f32,
}

impl Default for SpatialParams {
    fn default() -> Self {
        Self {
            position: Vector3::new(0.0, 0.0, 0.0),
            velocity: Vector3::new(0.0, 0.0, 0.0),
            min_distance: REFERENCE_DISTANCE,
            max_distance: MAX_DISTANCE,
            rolloff_factor: ROLLOFF_FACTOR,
            cone_inner_angle: 360.0,
            cone_outer_angle: 360.0,
            cone_outer_gain: 1.0,
        }
    }
}

/// Listener parameters
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ListenerParams {
    pub position: Vector3<f32>,
    pub forward: Vector3<f32>,
    pub up: Vector3<f32>,
    pub velocity: Vector3<f32>,
}

impl Default for ListenerParams {
    fn default() -> Self {
        Self {
            position: Vector3::new(0.0, 0.0, 0.0),
            forward: Vector3::new(0.0, 0.0, -1.0),
            up: Vector3::new(0.0, 1.0, 0.0),
            velocity: Vector3::new(0.0, 0.0, 0.0),
        }
    }
}

/// Calculated spatial audio gains
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpatialGains {
    pub left_gain: f32,
    pub right_gain: f32,
    pub distance_attenuation: f32,
    pub doppler_factor: f32,
    pub cone_gain: f32,
    pub occlusion_factor: f32,
}

impl SpatialGains {
    pub fn new() -> Self {
        Self {
            left_gain: 1.0,
            right_gain: 1.0,
            distance_attenuation: 1.0,
            doppler_factor: 1.0,
            cone_gain: 1.0,
            occlusion_factor: 1.0,
        }
    }

    pub fn combined_gain(&self) -> f32 {
        self.distance_attenuation * self.cone_gain * self.occlusion_factor
    }
}

/// Calculate spatial audio gains for a source relative to listener
pub fn calculate_spatial_gains(
    source: &SpatialParams,
    listener: &ListenerParams,
) -> SpatialGains {
    let mut gains = SpatialGains::new();

    // Vector from listener to source
    let to_source = source.position - listener.position;
    let distance = to_source.magnitude();

    // 1. Distance attenuation (inverse distance model)
    gains.distance_attenuation = calculate_distance_attenuation(
        distance,
        source.min_distance,
        source.max_distance,
        source.rolloff_factor,
    );

    // 2. Stereo panning (equal power panning)
    if distance > 0.001 {
        let dir_to_source = to_source / distance;
        let right = listener.forward.cross(listener.up).normalize();
        let pan = dir_to_source.dot(right).clamp(-1.0, 1.0);
        
        // Equal power panning: sin/cos for constant power
        // pan = -1 (left) -> angle = 0 -> left=1, right=0
        // pan = 1 (right) -> angle = PI/2 -> left=0, right=1
        let angle = (pan + 1.0) * std::f32::consts::FRAC_PI_4; // 0 to PI/2
        gains.left_gain = angle.cos();
        gains.right_gain = angle.sin();
    } else {
        // Source at listener position - center
        gains.left_gain = 1.0;
        gains.right_gain = 1.0;
    }

    // 3. Doppler effect
    gains.doppler_factor = calculate_doppler(
        listener.velocity,
        source.velocity,
        to_source,
        distance,
    );

    // 4. Directional cone attenuation
    gains.cone_gain = calculate_cone_gain(
        source,
        listener,
        to_source,
        distance,
    );

    // 5. Occlusion (simplified - would need raycasting in real engine)
    gains.occlusion_factor = 1.0; // Placeholder for occlusion system

    gains
}

/// Inverse distance attenuation model
fn calculate_distance_attenuation(
    distance: f32,
    min_distance: f32,
    max_distance: f32,
    rolloff_factor: f32,
) -> f32 {
    if distance <= min_distance {
        1.0
    } else if distance >= max_distance {
        0.0
    } else {
        let clamped_distance = distance.clamp(min_distance, max_distance);
        min_distance / (min_distance + rolloff_factor * (clamped_distance - min_distance))
    }
}

/// Doppler shift calculation
fn calculate_doppler(
    listener_vel: Vector3<f32>,
    source_vel: Vector3<f32>,
    to_source: Vector3<f32>,
    distance: f32,
) -> f32 {
    if distance < 0.001 {
        return 1.0;
    }

    let dir = to_source / distance;
    let relative_vel = source_vel - listener_vel;
    let relative_speed = relative_vel.dot(dir);
    
    let doppler = (SPEED_OF_SOUND - relative_speed) / SPEED_OF_SOUND;
    doppler.clamp(0.5, 2.0) * DOPPLER_FACTOR
}

/// Directional cone gain calculation
fn calculate_cone_gain(
    source: &SpatialParams,
    listener: &ListenerParams,
    to_source: Vector3<f32>,
    distance: f32,
) -> f32 {
    if source.cone_inner_angle >= 360.0 {
        return 1.0; // Omnidirectional
    }

    if distance < 0.001 {
        return 1.0;
    }

    let dir_to_source = to_source / distance;
    let source_forward = listener.forward; // Simplified - would use source orientation
    let angle = source_forward.dot(dir_to_source).acos() * 180.0 / std::f32::consts::PI;

    if angle <= source.cone_inner_angle * 0.5 {
        1.0
    } else if angle >= source.cone_outer_angle * 0.5 {
        source.cone_outer_gain
    } else {
        // Interpolate between inner and outer
        let t = (angle - source.cone_inner_angle * 0.5) / 
                (source.cone_outer_angle * 0.5 - source.cone_inner_angle * 0.5);
        1.0 + (source.cone_outer_gain - 1.0) * t
    }
}

/// HRTF-like binaural processing (simplified)
pub fn apply_hrtf(gains: &mut SpatialGains, elevation: f32) {
    // Simple elevation-based spectral cue simulation
    // Real HRTF would use convolution with measured impulse responses
    let elevation_factor = (elevation + 90.0) / 180.0; // -90 to +90 -> 0 to 1
    
    // Slight high-frequency rolloff for rear/elevated sources
    // This is a very simplified approximation
    if elevation_factor < 0.5 {
        // Front hemisphere - slight boost to front
        gains.left_gain *= 1.0 + elevation_factor * 0.1;
        gains.right_gain *= 1.0 + elevation_factor * 0.1;
    } else {
        // Rear hemisphere - slight attenuation
        let rear_factor = (elevation_factor - 0.5) * 2.0;
        gains.left_gain *= 1.0 - rear_factor * 0.15;
        gains.right_gain *= 1.0 - rear_factor * 0.15;
    }
}

/// Reverb send calculation based on distance
pub fn calculate_reverb_send(distance: f32, max_distance: f32, reverb_zone: f32) -> f32 {
    if distance <= reverb_zone {
        0.0
    } else if distance >= max_distance {
        1.0
    } else {
        (distance - reverb_zone) / (max_distance - reverb_zone)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cgmath::Vector3;

    #[test]
    fn test_distance_attenuation() {
        let gains = calculate_spatial_gains(
            &SpatialParams {
                position: Vector3::new(10.0, 0.0, 0.0),
                min_distance: 1.0,
                max_distance: 100.0,
                rolloff_factor: 1.0,
                ..Default::default()
            },
            &ListenerParams {
                position: Vector3::new(0.0, 0.0, 0.0),
                ..Default::default()
            },
        );
        
        // At 10 units with min=1, max=100, rolloff=1: 1 / (1 + 1*(10-1)) = 1/10 = 0.1
        assert!((gains.distance_attenuation - 0.1).abs() < 0.01);
    }

    #[test]
    fn test_stereo_panning_left() {
        let gains = calculate_spatial_gains(
            &SpatialParams {
                position: Vector3::new(-10.0, 0.0, 0.0), // Left
                ..Default::default()
            },
            &ListenerParams {
                position: Vector3::new(0.0, 0.0, 0.0),
                forward: Vector3::new(0.0, 0.0, -1.0),
                up: Vector3::new(0.0, 1.0, 0.0),
                ..Default::default()
            },
        );
        
        // Source on left should have higher left gain
        assert!(gains.left_gain > gains.right_gain);
    }

    #[test]
    fn test_stereo_panning_right() {
        let gains = calculate_spatial_gains(
            &SpatialParams {
                position: Vector3::new(10.0, 0.0, 0.0), // Right
                ..Default::default()
            },
            &ListenerParams {
                position: Vector3::new(0.0, 0.0, 0.0),
                forward: Vector3::new(0.0, 0.0, -1.0),
                up: Vector3::new(0.0, 1.0, 0.0),
                ..Default::default()
            },
        );
        
        // Source on right should have higher right gain
        assert!(gains.right_gain > gains.left_gain);
    }

    #[test]
    fn test_doppler_approaching() {
        let gains = calculate_spatial_gains(
            &SpatialParams {
                position: Vector3::new(10.0, 0.0, 0.0),
                velocity: Vector3::new(-10.0, 0.0, 0.0), // Moving toward listener
                ..Default::default()
            },
            &ListenerParams {
                position: Vector3::new(0.0, 0.0, 0.0),
                velocity: Vector3::new(0.0, 0.0, 0.0),
                ..Default::default()
            },
        );
        
        // Approaching source should have higher pitch (doppler > 1)
        assert!(gains.doppler_factor > 1.0);
    }

    #[test]
    fn test_doppler_receding() {
        let gains = calculate_spatial_gains(
            &SpatialParams {
                position: Vector3::new(10.0, 0.0, 0.0),
                velocity: Vector3::new(10.0, 0.0, 0.0), // Moving away from listener
                ..Default::default()
            },
            &ListenerParams {
                position: Vector3::new(0.0, 0.0, 0.0),
                velocity: Vector3::new(0.0, 0.0, 0.0),
                ..Default::default()
            },
        );
        
        // Receding source should have lower pitch (doppler < 1)
        assert!(gains.doppler_factor < 1.0);
    }

    #[test]
    fn test_cone_attenuation() {
        let gains = calculate_spatial_gains(
            &SpatialParams {
                position: Vector3::new(0.0, 0.0, 10.0), // Behind listener (positive Z)
                cone_inner_angle: 180.0, // Front hemisphere only
                cone_outer_angle: 360.0,
                cone_outer_gain: 0.1,
                ..Default::default()
            },
            &ListenerParams {
                position: Vector3::new(0.0, 0.0, 0.0),
                forward: Vector3::new(0.0, 0.0, -1.0),
                up: Vector3::new(0.0, 1.0, 0.0),
                ..Default::default()
            },
        );
        
        // Source behind listener with 180 degree cone should be attenuated
        assert!(gains.cone_gain < 1.0);
    }
}