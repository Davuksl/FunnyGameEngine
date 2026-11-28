//! Audio listener implementation
//! Represents the 3D position, orientation, and velocity of the audio listener

use cgmath::{Vector3, Matrix4, Quaternion, Deg, Rotation3, InnerSpace, MetricSpace};
use crate::audio::spatial::{ListenerParams, SpatialParams, SpatialGains, calculate_spatial_gains};

/// Audio listener for 3D spatial audio
pub struct AudioListener {
    params: ListenerParams,
    // For smooth interpolation
    target_position: Vector3<f32>,
    target_forward: Vector3<f32>,
    target_up: Vector3<f32>,
    interpolation_speed: f32,
}

impl AudioListener {
    pub fn new() -> Self {
        Self {
            params: ListenerParams::default(),
            target_position: Vector3::new(0.0, 0.0, 0.0),
            target_forward: Vector3::new(0.0, 0.0, -1.0),
            target_up: Vector3::new(0.0, 1.0, 0.0),
            interpolation_speed: 15.0, // units per second
        }
    }

    /// Set listener transform directly (immediate)
    pub fn set_transform(&mut self, position: Vector3<f32>, forward: Vector3<f32>, up: Vector3<f32>, velocity: Vector3<f32>) {
        self.params.position = position;
        self.params.forward = forward.normalize();
        self.params.up = up.normalize();
        self.params.velocity = velocity;
        
        // Also update targets
        self.target_position = position;
        self.target_forward = forward.normalize();
        self.target_up = up.normalize();
    }

    /// Set target transform for smooth interpolation
    pub fn set_target_transform(&mut self, position: Vector3<f32>, forward: Vector3<f32>, up: Vector3<f32>) {
        self.target_position = position;
        self.target_forward = forward.normalize();
        self.target_up = up.normalize();
    }

    /// Update listener with smooth interpolation
    pub fn update(&mut self, dt: f32) {
        let t = (self.interpolation_speed * dt).min(1.0);
        
        self.params.position = self.lerp(self.params.position, self.target_position, t);
        self.params.forward = self.slerp_vec3(self.params.forward, self.target_forward, t).normalize();
        self.params.up = self.slerp_vec3(self.params.up, self.target_up, t).normalize();
    }

    /// Get current listener parameters
    pub fn params(&self) -> ListenerParams {
        self.params
    }

    /// Get position
    pub fn position(&self) -> Vector3<f32> {
        self.params.position
    }

    /// Get forward vector
    pub fn forward(&self) -> Vector3<f32> {
        self.params.forward
    }

    /// Get up vector
    pub fn up(&self) -> Vector3<f32> {
        self.params.up
    }

    /// Get right vector
    pub fn right(&self) -> Vector3<f32> {
        self.params.forward.cross(self.params.up).normalize()
    }

    /// Get velocity
    pub fn velocity(&self) -> Vector3<f32> {
        self.params.velocity
    }

    /// Set velocity (for Doppler effect)
    pub fn set_velocity(&mut self, velocity: Vector3<f32>) {
        self.params.velocity = velocity;
    }

    /// Calculate spatial gains for a source
    pub fn calculate_gains(&self, source: &SpatialParams) -> SpatialGains {
        calculate_spatial_gains(source, &self.params)
    }

    /// Get view matrix (for audio rendering alignment with graphics)
    pub fn view_matrix(&self) -> Matrix4<f32> {
        Matrix4::look_at_rh(
            cgmath::Point3::new(self.params.position.x, self.params.position.y, self.params.position.z),
            cgmath::Point3::new(
                self.params.position.x + self.params.forward.x,
                self.params.position.y + self.params.forward.y,
                self.params.position.z + self.params.forward.z,
            ),
            self.params.up,
        )
    }

    /// Get orientation as quaternion
    pub fn orientation(&self) -> Quaternion<f32> {
        let forward = self.params.forward;
        let up = self.params.up;
        let right = forward.cross(up).normalize();
        
        // Create rotation matrix from basis vectors (use Matrix3 for quaternion conversion)
        let mat = cgmath::Matrix3::new(
            right.x, up.x, -forward.x,
            right.y, up.y, -forward.y,
            right.z, up.z, -forward.z,
        );
        
        Quaternion::from(mat)
    }

    /// Set interpolation speed
    pub fn set_interpolation_speed(&mut self, speed: f32) {
        self.interpolation_speed = speed.max(0.0);
    }

    // Linear interpolation for vectors
    fn lerp(&self, a: Vector3<f32>, b: Vector3<f32>, t: f32) -> Vector3<f32> {
        a + (b - a) * t
    }

    // Spherical linear interpolation for direction vectors
    fn slerp_vec3(&self, a: Vector3<f32>, b: Vector3<f32>, t: f32) -> Vector3<f32> {
        let dot = a.dot(b).clamp(-1.0, 1.0);
        
        if dot > 0.9995 {
            // Very close, use linear interpolation
            return self.lerp(a, b, t).normalize();
        }
        
        let theta = dot.acos();
        let sin_theta = theta.sin();
        
        let weight_a = ((1.0 - t) * theta).sin() / sin_theta;
        let weight_b = (t * theta).sin() / sin_theta;
        
        a * weight_a + b * weight_b
    }
}

impl Default for AudioListener {
    fn default() -> Self {
        Self::new()
    }
}

/// Listener controller for FPS-style movement
pub struct ListenerController {
    pub move_speed: f32,
    pub rotate_speed: f32,
    pub yaw: f32,
    pub pitch: f32,
}

impl ListenerController {
    pub fn new() -> Self {
        Self {
            move_speed: 10.0,
            rotate_speed: 0.002,
            yaw: 0.0,
            pitch: 0.0,
        }
    }

    pub fn update(&mut self, listener: &mut AudioListener, dt: f32, input: &ListenerInput) {
        let mut velocity = Vector3::new(0.0, 0.0, 0.0);
        let forward = listener.forward();
        let right = listener.right();
        
        // Movement
        if input.forward { velocity += forward; }
        if input.backward { velocity -= forward; }
        if input.left { velocity -= right; }
        if input.right { velocity += right; }
        if input.up { velocity += listener.up(); }
        if input.down { velocity -= listener.up(); }
        
        if velocity.magnitude2() > 0.0 {
            velocity = velocity.normalize() * self.move_speed;
        }
        
        // Rotation
        self.yaw += input.mouse_x * self.rotate_speed;
        self.pitch = (self.pitch + input.mouse_y * self.rotate_speed).clamp(-1.55, 1.55); // ~89 degrees
        
        // Update forward vector from yaw/pitch
        let cos_pitch = self.pitch.cos();
        let new_forward = Vector3::new(
            self.yaw.sin() * cos_pitch,
            self.pitch.sin(),
            -self.yaw.cos() * cos_pitch,
        ).normalize();
        
        // Set new target transform
        let new_position = listener.position() + velocity * dt;
        listener.set_target_transform(new_position, new_forward, listener.up());
        listener.set_velocity(velocity);
    }
}

/// Input for listener controller
#[derive(Debug, Clone, Copy, Default)]
pub struct ListenerInput {
    pub forward: bool,
    pub backward: bool,
    pub left: bool,
    pub right: bool,
    pub up: bool,
    pub down: bool,
    pub mouse_x: f32,
    pub mouse_y: f32,
}

#[cfg(test)]
mod tests {
    use super::*;
    use cgmath::Vector3;

    #[test]
    fn test_listener_creation() {
        let listener = AudioListener::new();
        assert_eq!(listener.position(), Vector3::new(0.0, 0.0, 0.0));
        assert_eq!(listener.forward(), Vector3::new(0.0, 0.0, -1.0));
        assert_eq!(listener.up(), Vector3::new(0.0, 1.0, 0.0));
    }

    #[test]
    fn test_listener_transform() {
        let mut listener = AudioListener::new();
        listener.set_transform(
            Vector3::new(1.0, 2.0, 3.0),
            Vector3::new(0.0, 0.0, -1.0),
            Vector3::new(0.0, 1.0, 0.0),
            Vector3::new(0.1, 0.0, 0.0),
        );
        
        assert_eq!(listener.position(), Vector3::new(1.0, 2.0, 3.0));
        assert_eq!(listener.velocity(), Vector3::new(0.1, 0.0, 0.0));
    }

    #[test]
    fn test_listener_interpolation() {
        let mut listener = AudioListener::new();
        listener.set_target_transform(
            Vector3::new(10.0, 0.0, 0.0),
            Vector3::new(1.0, 0.0, 0.0),
            Vector3::new(0.0, 1.0, 0.0),
        );
        
        // Update with large dt to reach target
        listener.update(10.0);
        
        assert!((listener.position() - Vector3::new(10.0, 0.0, 0.0)).magnitude() < 0.1);
    }

    #[test]
    fn test_right_vector() {
        let mut listener = AudioListener::new();
        listener.set_transform(
            Vector3::new(0.0, 0.0, 0.0),
            Vector3::new(0.0, 0.0, -1.0),
            Vector3::new(0.0, 1.0, 0.0),
            Vector3::new(0.0, 0.0, 0.0),
        );
        
        let right = listener.right();
        // Forward (0,0,-1) cross Up (0,1,0) = Right (1,0,0)
        assert!((right - Vector3::new(1.0, 0.0, 0.0)).magnitude() < 0.001);
    }

    #[test]
    fn test_listener_controller() {
        let mut listener = AudioListener::new();
        let mut controller = ListenerController::new();
        
        let input = ListenerInput {
            forward: true,
            mouse_x: 0.0,
            mouse_y: 0.0,
            ..Default::default()
        };
        
        controller.update(&mut listener, 1.0, &input);
        listener.update(1.0); // Apply the transform
        
        // Should have moved forward
        assert!(listener.position().z < 0.0);
    }
}