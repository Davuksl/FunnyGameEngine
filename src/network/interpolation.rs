//! Snapshot interpolation for smooth remote entity rendering
//! Implements time-based interpolation between server snapshots with jitter buffer

use std::collections::VecDeque;
use cgmath::{Vector3, Quaternion, Deg, Rotation3, MetricSpace, InnerSpace, EuclideanSpace};
use crate::network::{EntityState, config::*};

/// Interpolated entity state for rendering
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct InterpolatedState {
    pub position: Vector3<f32>,
    pub rotation: Vector3<f32>, // Euler angles
    pub velocity: Vector3<f32>,
    pub health: f32,
    pub liquid_level: f32,
    pub is_leaking: bool,
}

impl InterpolatedState {
    pub fn new() -> Self {
        Self {
            position: Vector3::new(0.0, 0.0, 0.0),
            rotation: Vector3::new(0.0, 0.0, 0.0),
            velocity: Vector3::new(0.0, 0.0, 0.0),
            health: 100.0,
            liquid_level: 1.0,
            is_leaking: false,
        }
    }
}

/// Snapshot for interpolation buffer
#[derive(Debug, Clone)]
pub struct EntitySnapshot {
    pub sequence: u32,
    pub timestamp: u64,
    pub state: EntityState,
}

/// Jitter buffer for handling network variance
pub struct JitterBuffer {
    snapshots: VecDeque<EntitySnapshot>,
    max_size: usize,
    target_latency: f32, // ms
    current_latency: f32,
}

impl JitterBuffer {
    pub fn new(max_size: usize, target_latency_ms: f32) -> Self {
        Self {
            snapshots: VecDeque::with_capacity(max_size),
            max_size,
            target_latency: target_latency_ms,
            current_latency: target_latency_ms,
        }
    }

    pub fn push(&mut self, snapshot: EntitySnapshot) {
        // Insert in sequence order
        let insert_pos = self.snapshots.iter()
            .position(|s| s.sequence > snapshot.sequence)
            .unwrap_or(self.snapshots.len());
        
        self.snapshots.insert(insert_pos, snapshot);
        
        // Maintain max size
        while self.snapshots.len() > self.max_size {
            self.snapshots.pop_front();
        }
        
        // Adjust latency based on jitter
        self.update_latency_estimate();
    }

    /// Get interpolated state at given render time
    pub fn get_interpolated_state(
        &self,
        render_time: u64,
        interpolation_delay: f32,
    ) -> Option<InterpolatedState> {
        if self.snapshots.len() < 2 {
            return self.snapshots.back().map(|s| self.entity_state_to_interpolated(&s.state));
        }

        let target_time = render_time as f32 - interpolation_delay;
        
        // Find two snapshots to interpolate between
        let mut prev_idx = None;
        let mut next_idx = None;
        
        for (i, snap) in self.snapshots.iter().enumerate() {
            let snap_time = snap.timestamp as f32;
            if snap_time <= target_time {
                prev_idx = Some(i);
            } else if next_idx.is_none() {
                next_idx = Some(i);
                break;
            }
        }

        match (prev_idx, next_idx) {
            (Some(prev), Some(next)) => {
                let prev_snap = &self.snapshots[prev];
                let next_snap = &self.snapshots[next];
                
                let prev_time = prev_snap.timestamp as f32;
                let next_time = next_snap.timestamp as f32;
                let delta_time = next_time - prev_time;
                
                if delta_time <= 0.0 {
                    return Some(self.entity_state_to_interpolated(&next_snap.state));
                }
                
                let alpha = ((target_time - prev_time) / delta_time).clamp(0.0, 1.0);
                Some(self.interpolate_states(&prev_snap.state, &next_snap.state, alpha))
            }
            (Some(prev), None) => {
                // Target time is after latest snapshot - extrapolate slightly
                Some(self.entity_state_to_interpolated(&self.snapshots[prev].state))
            }
            (None, Some(next)) => {
                // Target time is before earliest snapshot
                Some(self.entity_state_to_interpolated(&self.snapshots[next].state))
            }
            (None, None) => None,
        }
    }

    /// Get latest snapshot (for entities that don't interpolate well)
    pub fn get_latest(&self) -> Option<&EntitySnapshot> {
        self.snapshots.back()
    }

    fn update_latency_estimate(&mut self) {
        if self.snapshots.len() < 3 {
            return;
        }
        
        // Calculate inter-arrival times
        let mut intervals = Vec::new();
        for i in 1..self.snapshots.len() {
            let interval = self.snapshots[i].timestamp as f32 - self.snapshots[i-1].timestamp as f32;
            if interval > 0.0 && interval < 200.0 { // Ignore outliers
                intervals.push(interval);
            }
        }
        
        if intervals.is_empty() {
            return;
        }
        
        // Use median + 2*std_dev for robust latency estimate
        intervals.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let median = intervals[intervals.len() / 2];
        
        let mean = intervals.iter().sum::<f32>() / intervals.len() as f32;
        let variance = intervals.iter()
            .map(|x| (x - mean).powi(2))
            .sum::<f32>() / intervals.len() as f32;
        let std_dev = variance.sqrt();
        
        self.current_latency = (median + 2.0 * std_dev).clamp(50.0, 200.0);
    }

    fn entity_state_to_interpolated(&self, state: &EntityState) -> InterpolatedState {
        InterpolatedState {
            position: state.position,
            rotation: state.rotation,
            velocity: state.velocity,
            health: state.health,
            liquid_level: state.liquid_level,
            is_leaking: state.is_leaking,
        }
    }

    fn interpolate_states(&self, a: &EntityState, b: &EntityState, alpha: f32) -> InterpolatedState {
        // Linear interpolation for position and velocity
        let position = a.position + (b.position - a.position) * alpha;
        let velocity = a.velocity + (b.velocity - a.velocity) * alpha;
        
        // Spherical linear interpolation for rotation
        let rot_a = euler_to_quaternion(a.rotation);
        let rot_b = euler_to_quaternion(b.rotation);
        let rotation_quat = rot_a.slerp(rot_b, alpha);
        let rotation = quaternion_to_euler(rotation_quat);
        
        // Linear interpolation for scalar values
        let health = a.health + (b.health - a.health) * alpha;
        let liquid_level = a.liquid_level + (b.liquid_level - a.liquid_level) * alpha;
        
        // Boolean - use later snapshot
        let is_leaking = b.is_leaking;
        
        InterpolatedState {
            position,
            rotation,
            velocity,
            health,
            liquid_level,
            is_leaking,
        }
    }

    pub fn current_latency(&self) -> f32 {
        self.current_latency
    }

    pub fn snapshot_count(&self) -> usize {
        self.snapshots.len()
    }

    pub fn clear(&mut self) {
        self.snapshots.clear();
    }
}

/// Interpolation manager for multiple entities
pub struct InterpolationManager {
    buffers: std::collections::HashMap<u32, JitterBuffer>,
    interpolation_delay: f32,
    max_snapshots: usize,
}

impl InterpolationManager {
    pub fn new(interpolation_delay_ms: f32, max_snapshots: usize) -> Self {
        Self {
            buffers: std::collections::HashMap::new(),
            interpolation_delay: interpolation_delay_ms,
            max_snapshots,
        }
    }

    pub fn set_interpolation_delay(&mut self, delay_ms: f32) {
        self.interpolation_delay = delay_ms;
    }

    /// Add snapshot for an entity
    pub fn add_snapshot(&mut self, entity_id: u32, snapshot: EntitySnapshot) {
        let buffer = self.buffers.entry(entity_id).or_insert_with(|| {
            JitterBuffer::new(self.max_snapshots, self.interpolation_delay)
        });
        buffer.push(snapshot);
    }

    /// Get interpolated state for rendering
    pub fn get_interpolated_state(
        &self,
        entity_id: u32,
        render_time: u64,
    ) -> Option<InterpolatedState> {
        self.buffers.get(&entity_id)?
            .get_interpolated_state(render_time, self.interpolation_delay)
    }

    /// Get all interpolated states for current render time
    pub fn get_all_interpolated(&self, render_time: u64) -> Vec<(u32, InterpolatedState)> {
        let mut result = Vec::new();
        for (id, buffer) in &self.buffers {
            if let Some(state) = buffer.get_interpolated_state(render_time, self.interpolation_delay) {
                result.push((*id, state));
            }
        }
        result
    }

    /// Remove entity buffer
    pub fn remove_entity(&mut self, entity_id: u32) {
        self.buffers.remove(&entity_id);
    }

    /// Clear old snapshots (call periodically)
    pub fn cleanup(&mut self, current_time: u64, max_age_ms: u64) {
        self.buffers.retain(|_, buffer| {
            if let Some(latest) = buffer.get_latest() {
                current_time.saturating_sub(latest.timestamp) < max_age_ms
            } else {
                false
            }
        });
    }

    pub fn buffer_count(&self) -> usize {
        self.buffers.len()
    }

    pub fn total_snapshots(&self) -> usize {
        self.buffers.values().map(|b| b.snapshot_count()).sum()
    }
}

/// Convert Euler angles (degrees) to quaternion
fn euler_to_quaternion(euler: Vector3<f32>) -> Quaternion<f32> {
    Quaternion::from_angle_z(Deg(euler.z))
        * Quaternion::from_angle_y(Deg(euler.y))
        * Quaternion::from_angle_x(Deg(euler.x))
}

/// Convert quaternion to Euler angles (degrees)
fn quaternion_to_euler(q: Quaternion<f32>) -> Vector3<f32> {
    // Extract Euler angles from quaternion using cgmath's Euler conversion
    let euler: cgmath::Euler<cgmath::Rad<f32>> = q.into();
    let (roll, pitch, yaw) = (euler.x.0, euler.y.0, euler.z.0); // Rad is a tuple struct
    let rad_to_deg = 180.0 / std::f32::consts::PI;
    Vector3::new(roll * rad_to_deg, pitch * rad_to_deg, yaw * rad_to_deg)
}

/// Extrapolation for when snapshots are delayed
pub struct Extrapolator {
    last_state: Option<InterpolatedState>,
    last_update: u64,
    max_extrapolation_ms: f32,
}

impl Extrapolator {
    pub fn new(max_extrapolation_ms: f32) -> Self {
        Self {
            last_state: None,
            last_update: 0,
            max_extrapolation_ms,
        }
    }

    pub fn update(&mut self, state: InterpolatedState, timestamp: u64) {
        self.last_state = Some(state);
        self.last_update = timestamp;
    }

    pub fn extrapolate(&self, current_time: u64) -> Option<InterpolatedState> {
        let Some(mut state) = self.last_state else { return None; };
        let dt = (current_time as f32 - self.last_update as f32) / 1000.0; // seconds
        
        if dt > self.max_extrapolation_ms / 1000.0 {
            return None; // Too much time passed
        }
        
        // Simple linear extrapolation
        state.position += state.velocity * dt;
        Some(state)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cgmath::Vector3;
    use crate::types::EntityCategory;

    #[test]
    fn test_jitter_buffer() {
        let mut buffer = JitterBuffer::new(64, 100.0);
        
        let snap1 = EntitySnapshot {
            sequence: 1,
            timestamp: 1000,
            state: EntityState::new(1, EntityCategory::Standard),
        };
        buffer.push(snap1);
        
        let mut state2 = EntityState::new(1, EntityCategory::Standard);
        state2.position = Vector3::new(10.0, 0.0, 0.0);
        let snap2 = EntitySnapshot {
            sequence: 2,
            timestamp: 1016,
            state: state2,
        };
        buffer.push(snap2);
        
        // Interpolate at midpoint
        let interpolated = buffer.get_interpolated_state(1008, 0.0);
        assert!(interpolated.is_some());
        let interp = interpolated.unwrap();
        assert!(interp.position.x > 0.0 && interp.position.x < 10.0);
    }

    #[test]
    fn test_interpolation_manager() {
        let mut manager = InterpolationManager::new(100.0, 64);
        
        let snap = EntitySnapshot {
            sequence: 1,
            timestamp: 1000,
            state: EntityState::new(1, EntityCategory::Standard),
        };
        manager.add_snapshot(1, snap);
        
        let state = manager.get_interpolated_state(1, 1050);
        assert!(state.is_some());
    }

    #[test]
    fn test_rotation_interpolation() {
        let rot_a = Vector3::new(0.0, 0.0, 0.0);
        let rot_b = Vector3::new(0.0, 90.0, 0.0);
        
        let q_a = euler_to_quaternion(rot_a);
        let q_b = euler_to_quaternion(rot_b);
        
        let q_mid = q_a.slerp(q_b, 0.5);
        let euler_mid = quaternion_to_euler(q_mid);
        
        // Should be approximately 45 degrees yaw
        assert!((euler_mid.y - 45.0).abs() < 1.0);
    }

    #[test]
    fn test_extrapolator() {
        let mut extrap = Extrapolator::new(200.0);
        
        let mut state = InterpolatedState::new();
        state.position = Vector3::new(0.0, 0.0, 0.0);
        state.velocity = Vector3::new(10.0, 0.0, 0.0);
        
        extrap.update(state, 1000);
        
        // Extrapolate 50ms forward
        let extrapolated = extrap.extrapolate(1050);
        assert!(extrapolated.is_some());
        let ext = extrapolated.unwrap();
        assert!((ext.position.x - 0.5).abs() < 0.01); // 10 * 0.05 = 0.5
    }
}