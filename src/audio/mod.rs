use cgmath::{Point3, Vector3, InnerSpace};

#[derive(Debug, Clone)]
pub struct AudioSource {
    pub position: Point3<f32>,
    pub max_distance: f32,
    pub volume: f32,
    pub pitch: f32,
    pub is_playing: bool,
}

impl AudioSource {
    pub fn new(position: Point3<f32>, max_distance: f32, volume: f32) -> Self {
        Self {
            position,
            max_distance,
            volume,
            pitch: 1.0,
            is_playing: false,
        }
    }

    /// Calculates spatial gain and stereo panning [-1.0 (left), 1.0 (right)]
    pub fn calculate_spatial(&self, listener_pos: Point3<f32>, _listener_forward: Vector3<f32>, listener_right: Vector3<f32>) -> (f32, f32) {
        let delta = self.position - listener_pos;
        let dist = delta.magnitude();

        if dist >= self.max_distance {
            return (0.0, 0.0);
        }

        // Inverse distance attenuation with smooth rolloff
        let gain = (1.0 - (dist / self.max_distance)).clamp(0.0, 1.0) * self.volume;

        // Stereo panning based on listener right vector dot product
        let dir = if dist > 0.001 { delta / dist } else { Vector3::new(0.0, 0.0, 0.0) };
        let pan = dir.dot(listener_right).clamp(-1.0, 1.0);

        (gain, pan)
    }
}

pub struct AudioBus {
    pub sources: Vec<AudioSource>,
    pub master_volume: f32,
}

impl AudioBus {
    pub fn new() -> Self {
        Self {
            sources: Vec::new(),
            master_volume: 1.0,
        }
    }

    pub fn trigger_impact(&mut self, pos: Point3<f32>, volume: f32) {
        let mut src = AudioSource::new(pos, 35.0, volume);
        src.is_playing = true;
        self.sources.push(src);
    }

    pub fn update(&mut self) {
        // Clean up finished sources
        self.sources.retain(|s| s.is_playing);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_spatial_audio_attenuation() {
        let src = AudioSource::new(Point3::new(0.0, 0.0, 10.0), 20.0, 1.0);
        let listener = Point3::new(0.0, 0.0, 0.0);
        let forward = Vector3::new(0.0, 0.0, 1.0);
        let right = Vector3::new(1.0, 0.0, 0.0);

        let (gain, pan) = src.calculate_spatial(listener, forward, right);
        assert!((gain - 0.5).abs() < 0.01, "At 10m of 20m max, gain should be ~0.5");
        assert!((pan - 0.0).abs() < 0.01, "Source straight ahead should have 0 pan");
    }

    #[test]
    fn test_spatial_audio_panning_right() {
        let src = AudioSource::new(Point3::new(5.0, 0.0, 0.0), 20.0, 1.0);
        let listener = Point3::new(0.0, 0.0, 0.0);
        let forward = Vector3::new(0.0, 0.0, 1.0);
        let right = Vector3::new(1.0, 0.0, 0.0);

        let (_, pan) = src.calculate_spatial(listener, forward, right);
        assert!(pan > 0.8, "Source to the right should have strong positive pan");
    }
}
