//! Client-side prediction for smooth local player movement
//! Implements input prediction, server reconciliation, and prediction error correction

use std::collections::VecDeque;
use cgmath::{Vector3, Quaternion, Deg, Rotation3, MetricSpace, InnerSpace, Rotation};
use crate::network::config::*;

/// Predicted input frame
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct InputFrame {
    pub sequence: u32,
    pub timestamp: u64,
    pub move_forward: bool,
    pub move_backward: bool,
    pub move_left: bool,
    pub move_right: bool,
    pub jump: bool,
    pub crouch: bool,
    pub yaw: f32,
    pub pitch: f32,
}

impl InputFrame {
    pub fn new(sequence: u32) -> Self {
        Self {
            sequence,
            timestamp: current_timestamp(),
            move_forward: false,
            move_backward: false,
            move_left: false,
            move_right: false,
            jump: false,
            crouch: false,
            yaw: 0.0,
            pitch: 0.0,
        }
    }

    pub fn get_move_vector(&self) -> Vector3<f32> {
        let mut dir = Vector3::new(0.0, 0.0, 0.0);
        if self.move_forward { dir.z -= 1.0; }
        if self.move_backward { dir.z += 1.0; }
        if self.move_left { dir.x -= 1.0; }
        if self.move_right { dir.x += 1.0; }
        dir
    }
}

/// Predicted entity state
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PredictedState {
    pub position: Vector3<f32>,
    pub velocity: Vector3<f32>,
    pub rotation: Vector3<f32>, // Euler angles (yaw, pitch, roll)
    pub on_ground: bool,
    pub sequence: u32,
}

impl PredictedState {
    pub fn new() -> Self {
        Self {
            position: Vector3::new(0.0, 0.0, 0.0),
            velocity: Vector3::new(0.0, 0.0, 0.0),
            rotation: Vector3::new(0.0, 0.0, 0.0),
            on_ground: true,
            sequence: 0,
        }
    }
}

/// Physics constants for prediction (must match server)
pub mod physics_constants {
    pub const GRAVITY: f32 = -18.0;
    pub const MOVE_SPEED: f32 = 8.0;
    pub const JUMP_IMPULSE: f32 = 12.0;
    pub const AIR_ACCELERATION: f32 = 4.0;
    pub const GROUND_ACCELERATION: f32 = 30.0;
    pub const GROUND_FRICTION: f32 = 8.0;
    pub const AIR_FRICTION: f32 = 0.5;
    pub const MAX_VEL_AIR: f32 = 15.0;
    pub const STEP_HEIGHT: f32 = 0.5;
    pub const PLAYER_HEIGHT: f32 = 1.8;
    pub const PLAYER_RADIUS: f32 = 0.4;
}

/// Client-side prediction system
pub struct PredictionSystem {
    // Current predicted state
    predicted_state: PredictedState,
    
    // Input history for reconciliation
    input_history: VecDeque<InputFrame>,
    max_history: usize,
    
    // Server state for reconciliation
    server_state: Option<PredictedState>,
    server_sequence: u32,
    
    // Prediction error tracking
    prediction_error: Vector3<f32>,
    error_correction_factor: f32,
    
    // Configuration
    prediction_frames: usize,
}

impl PredictionSystem {
    pub fn new() -> Self {
        Self {
            predicted_state: PredictedState::new(),
            input_history: VecDeque::with_capacity(PREDICTION_FRAMES * 2),
            max_history: PREDICTION_FRAMES * 2,
            server_state: None,
            server_sequence: 0,
            prediction_error: Vector3::new(0.0, 0.0, 0.0),
            error_correction_factor: 0.2, // Smooth correction over frames
            prediction_frames: PREDICTION_FRAMES,
        }
    }

    /// Set initial state (from server)
    pub fn set_initial_state(&mut self, position: Vector3<f32>, rotation: Vector3<f32>) {
        self.predicted_state.position = position;
        self.predicted_state.rotation = rotation;
        self.predicted_state.velocity = Vector3::new(0.0, 0.0, 0.0);
        self.predicted_state.on_ground = true;
    }

    /// Add input frame (called each client frame)
    pub fn add_input(&mut self, input: InputFrame) {
        self.input_history.push_back(input);
        if self.input_history.len() > self.max_history {
            self.input_history.pop_front();
        }
    }

    /// Run prediction for one frame
    pub fn predict(&mut self, dt: f32) -> PredictedState {
        // Find the latest unprocessed input
        let latest_input = self.input_history.back().copied().unwrap_or_else(|| {
            InputFrame::new(self.predicted_state.sequence)
        });

        // Apply physics prediction
        self.predicted_state = simulate_player_physics(
            self.predicted_state,
            &latest_input,
            dt,
        );
        self.predicted_state.sequence = self.predicted_state.sequence.wrapping_add(1);

        self.predicted_state
    }

    /// Get current predicted state
    pub fn predicted_state(&self) -> PredictedState {
        self.predicted_state
    }

    /// Receive server state (for reconciliation)
    pub fn receive_server_state(&mut self, state: PredictedState, sequence: u32) {
        self.server_state = Some(state);
        self.server_sequence = sequence;
    }

    /// Perform server reconciliation
    /// Returns corrected state if reconciliation occurred
    pub fn reconcile(&mut self) -> Option<PredictedState> {
        let server_state = self.server_state?;
        
        // Find input frame that matches server sequence
        let server_input_idx = self.input_history.iter()
            .position(|i| i.sequence == self.server_sequence);
        
        if server_input_idx.is_none() {
            // Server state is too old or too new, just snap
            self.predicted_state = server_state;
            self.input_history.clear();
            return Some(self.predicted_state);
        }

        let server_input_idx = server_input_idx.unwrap();
        
        // Re-simulate from server state with confirmed inputs
        let mut reconciled_state = server_state;
        for input in self.input_history.drain(server_input_idx..).collect::<Vec<_>>() {
            // Use fixed timestep for deterministic replay
            reconciled_state = simulate_player_physics(reconciled_state, &input, 1.0 / 60.0);
        }
        
        // Calculate prediction error
        self.prediction_error = reconciled_state.position - self.predicted_state.position;
        
        // Apply correction (smooth for small errors, snap for large)
        let error_mag = self.prediction_error.magnitude();
        if error_mag > 1.0 {
            // Large error - snap immediately
            self.predicted_state = reconciled_state;
        } else if error_mag > 0.05 {
            // Medium error - smooth correction
            self.predicted_state.position += self.prediction_error * self.error_correction_factor;
        }
        // Small errors - let them correct naturally
        
        self.predicted_state.sequence = reconciled_state.sequence;
        Some(self.predicted_state)
    }

    /// Get prediction error magnitude
    pub fn prediction_error(&self) -> f32 {
        self.prediction_error.magnitude()
    }

    /// Get input history for sending to server
    pub fn get_pending_inputs(&self, ack_sequence: u32) -> Vec<InputFrame> {
        self.input_history.iter()
            .filter(|i| i.sequence > ack_sequence)
            .copied()
            .collect()
    }
}

/// Simulate player physics (must be deterministic and match server)
fn simulate_player_physics(state: PredictedState, input: &InputFrame, dt: f32) -> PredictedState {
    use physics_constants::*;
    
    let mut new_state = state;
    let move_dir = input.get_move_vector();
    
    // Calculate yaw rotation quaternion
    let yaw_quat = Quaternion::from_angle_y(Deg(input.yaw));
    
    // Transform move direction by yaw
    let world_move = yaw_quat.rotate_vector(move_dir);
    
    // Horizontal acceleration
    let horizontal_vel = Vector3::new(new_state.velocity.x, 0.0, new_state.velocity.z);
    let horizontal_speed = horizontal_vel.magnitude();
    
    let target_speed = if new_state.on_ground { MOVE_SPEED } else { MAX_VEL_AIR };
    let acceleration = if new_state.on_ground { GROUND_ACCELERATION } else { AIR_ACCELERATION };
    let friction = if new_state.on_ground { GROUND_FRICTION } else { AIR_FRICTION };
    
    // Apply acceleration in move direction
    if world_move.magnitude2() > 0.0 {
        let move_dir_normalized = world_move.normalize();
        let current_speed = horizontal_vel.dot(move_dir_normalized);
        
        if current_speed < target_speed {
            let accel = acceleration * dt;
            let new_speed = (current_speed + accel).min(target_speed);
            let speed_diff = new_speed - current_speed;
            
            new_state.velocity.x += move_dir_normalized.x * speed_diff;
            new_state.velocity.z += move_dir_normalized.z * speed_diff;
        }
    }
    
    // Apply friction
    if horizontal_speed > 0.0 {
        let friction_force = friction * dt;
        let new_speed = (horizontal_speed - friction_force).max(0.0);
        if horizontal_speed > 0.0 {
            let scale = new_speed / horizontal_speed;
            new_state.velocity.x *= scale;
            new_state.velocity.z *= scale;
        }
    }
    
    // Jump
    if input.jump && new_state.on_ground {
        new_state.velocity.y = JUMP_IMPULSE;
        new_state.on_ground = false;
    }
    
    // Apply gravity
    new_state.velocity.y += GRAVITY * dt;
    
    // Cap vertical velocity
    new_state.velocity.y = new_state.velocity.y.max(-50.0);
    
    // Integrate position
    new_state.position += new_state.velocity * dt;
    
    // Ground check (simple floor at y = PLAYER_HEIGHT/2)
    let ground_y = PLAYER_HEIGHT / 2.0;
    if new_state.position.y <= ground_y {
        new_state.position.y = ground_y;
        if new_state.velocity.y < 0.0 {
            new_state.velocity.y = 0.0;
            new_state.on_ground = true;
        }
    } else {
        new_state.on_ground = false;
    }
    
    // Update rotation (yaw/pitch from input)
    new_state.rotation.y = input.yaw;
    new_state.rotation.x = input.pitch.clamp(-89.0, 89.0);
    
    new_state
}

fn current_timestamp() -> u64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

/// Server-side input validation and simulation
pub struct ServerPrediction {
    // Authoritative state
    pub position: Vector3<f32>,
    pub velocity: Vector3<f32>,
    pub rotation: Vector3<f32>,
    pub on_ground: bool,
    
    // Last processed input sequence
    pub last_processed_sequence: u32,
}

impl ServerPrediction {
    pub fn new() -> Self {
        Self {
            position: Vector3::new(0.0, 1.0, 0.0),
            velocity: Vector3::new(0.0, 0.0, 0.0),
            rotation: Vector3::new(0.0, 0.0, 0.0),
            on_ground: true,
            last_processed_sequence: 0,
        }
    }

    /// Process client inputs (authoritative simulation)
    pub fn process_inputs(&mut self, inputs: &[InputFrame], dt: f32) -> PredictedState {
        let mut state = PredictedState {
            position: self.position,
            velocity: self.velocity,
            rotation: self.rotation,
            on_ground: self.on_ground,
            sequence: self.last_processed_sequence,
        };

        for input in inputs {
            state = simulate_player_physics(state, input, dt);
            self.last_processed_sequence = input.sequence;
        }

        // Update authoritative state
        self.position = state.position;
        self.velocity = state.velocity;
        self.rotation = state.rotation;
        self.on_ground = state.on_ground;

        state
    }

    /// Validate client position (anti-cheat)
    pub fn validate_position(&self, client_pos: Vector3<f32>, max_error: f32) -> bool {
        let error = (self.position - client_pos).magnitude();
        error <= max_error
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cgmath::Vector3;

    #[test]
    fn test_prediction_system() {
        let mut pred = PredictionSystem::new();
        pred.set_initial_state(Vector3::new(0.0, 1.0, 0.0), Vector3::new(0.0, 0.0, 0.0));
        
        let mut input = InputFrame::new(0);
        input.move_forward = true;
        input.yaw = 0.0;
        pred.add_input(input);
        
        let state = pred.predict(1.0 / 60.0);
        assert!(state.position.z < 0.0); // Moved forward (negative Z)
    }

    #[test]
    fn test_jump_prediction() {
        let mut pred = PredictionSystem::new();
        pred.set_initial_state(Vector3::new(0.0, 1.0, 0.0), Vector3::new(0.0, 0.0, 0.0));
        
        let mut input = InputFrame::new(0);
        input.jump = true;
        pred.add_input(input);
        
        let state = pred.predict(1.0 / 60.0);
        assert!(!state.on_ground);
        assert!(state.velocity.y > 0.0);
    }

    #[test]
    fn test_reconciliation() {
        let mut pred = PredictionSystem::new();
        pred.set_initial_state(Vector3::new(0.0, 1.0, 0.0), Vector3::new(0.0, 0.0, 0.0));
        
        // Client predicts movement
        for i in 0..10 {
            let mut input = InputFrame::new(i);
            input.move_forward = true;
            pred.add_input(input);
            pred.predict(1.0 / 60.0);
        }
        
        // Server says we're at a slightly different position
        let server_state = PredictedState {
            position: Vector3::new(0.0, 1.0, -1.5),
            velocity: Vector3::new(0.0, 0.0, -8.0),
            rotation: Vector3::new(0.0, 0.0, 0.0),
            on_ground: true,
            sequence: 10,
        };
        
        pred.receive_server_state(server_state, 10);
        let corrected = pred.reconcile();
        
        assert!(corrected.is_some());
    }

    #[test]
    fn test_server_prediction() {
        let mut server = ServerPrediction::new();
        
        let mut input = InputFrame::new(1);
        input.move_forward = true;
        input.yaw = 0.0;
        
        let state = server.process_inputs(&[input], 1.0 / 60.0);
        assert!(state.position.z < 0.0);
        assert_eq!(server.last_processed_sequence, 1);
    }

    #[test]
    fn test_deterministic_simulation() {
        // Same inputs should produce same results
        let state1 = simulate_player_physics(
            PredictedState::new(),
            &InputFrame::new(0),
            1.0 / 60.0,
        );
        
        let state2 = simulate_player_physics(
            PredictedState::new(),
            &InputFrame::new(0),
            1.0 / 60.0,
        );
        
        assert_eq!(state1.position, state2.position);
        assert_eq!(state1.velocity, state2.velocity);
    }
}