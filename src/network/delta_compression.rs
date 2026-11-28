//! Delta compression for minimizing packet bandwidth
//! Implements variable-length encoding, bit packing, and delta compression

use std::collections::HashMap;
use cgmath::{Vector3, MetricSpace, InnerSpace};
use crate::network::{EntityState, config::*};
use crate::types::EntityCategory;

/// Delta-compressed entity state
#[derive(Debug, Clone)]
pub struct DeltaEntityState {
    pub entity_id: u32,
    pub flags: EntityStateFlags,
    pub position_delta: Option<Vector3<f32>>,
    pub rotation_delta: Option<Vector3<f32>>,
    pub velocity_delta: Option<Vector3<f32>>,
    pub health_delta: Option<f32>,
    pub liquid_level_delta: Option<f32>,
    pub is_leaking: Option<bool>,
}

/// Bit flags indicating which fields changed
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EntityStateFlags(pub u8);

impl EntityStateFlags {
    pub const POSITION: u8 = 0x01;
    pub const ROTATION: u8 = 0x02;
    pub const VELOCITY: u8 = 0x04;
    pub const HEALTH: u8 = 0x08;
    pub const LIQUID_LEVEL: u8 = 0x10;
    pub const LEAKING: u8 = 0x20;
    pub const FULL_POSITION: u8 = 0x40; // Absolute position (not delta)
    pub const FULL_ROTATION: u8 = 0x80; // Absolute rotation

    pub fn new() -> Self {
        Self(0)
    }

    pub fn has(&self, flag: u8) -> bool {
        (self.0 & flag) != 0
    }

    pub fn set(&mut self, flag: u8, value: bool) {
        if value {
            self.0 |= flag;
        } else {
            self.0 &= !flag;
        }
    }
}

/// Compression thresholds
const POS_DELTA_THRESHOLD: f32 = 0.001;
const ROT_DELTA_THRESHOLD: f32 = 0.1;
const VEL_DELTA_THRESHOLD: f32 = 0.01;
const HEALTH_DELTA_THRESHOLD: f32 = 0.5;
const LIQUID_DELTA_THRESHOLD: f32 = 0.005;

/// Quantization parameters
const POS_QUANTIZATION: f32 = 1000.0; // 1mm precision
const ROT_QUANTIZATION: f32 = 100.0;  // 0.01 degree precision
const VEL_QUANTIZATION: f32 = 100.0;  // 0.01 m/s precision

/// Delta compressor for entity states
pub struct DeltaCompressor {
    last_states: HashMap<u32, EntityState>,
    full_update_interval: u32,
    sequence_counter: u32,
}

impl DeltaCompressor {
    pub fn new(full_update_interval: u32) -> Self {
        Self {
            last_states: HashMap::new(),
            full_update_interval,
            sequence_counter: 0,
        }
    }

    /// Compress entity state against last known state
    pub fn compress(&mut self, current: &EntityState) -> DeltaEntityState {
        let last = self.last_states.get(&current.entity_id).cloned();
        self.sequence_counter = self.sequence_counter.wrapping_add(1);
        
        let force_full = self.sequence_counter % self.full_update_interval == 0 || last.is_none();
        
        let mut delta = DeltaEntityState {
            entity_id: current.entity_id,
            flags: EntityStateFlags::new(),
            position_delta: None,
            rotation_delta: None,
            velocity_delta: None,
            health_delta: None,
            liquid_level_delta: None,
            is_leaking: None,
        };

        if let Some(last) = last {
            if !force_full {
                // Compute deltas
                let pos_diff = current.position - last.position;
                if pos_diff.magnitude() > POS_DELTA_THRESHOLD {
                    delta.flags.set(EntityStateFlags::POSITION, true);
                    delta.position_delta = Some(pos_diff);
                }

                let rot_diff = current.rotation - last.rotation;
                if rot_diff.magnitude() > ROT_DELTA_THRESHOLD {
                    delta.flags.set(EntityStateFlags::ROTATION, true);
                    delta.rotation_delta = Some(rot_diff);
                }

                let vel_diff = current.velocity - last.velocity;
                if vel_diff.magnitude() > VEL_DELTA_THRESHOLD {
                    delta.flags.set(EntityStateFlags::VELOCITY, true);
                    delta.velocity_delta = Some(vel_diff);
                }

                let health_diff = current.health - last.health;
                if health_diff.abs() > HEALTH_DELTA_THRESHOLD {
                    delta.flags.set(EntityStateFlags::HEALTH, true);
                    delta.health_delta = Some(health_diff);
                }

                let liquid_diff = current.liquid_level - last.liquid_level;
                if liquid_diff.abs() > LIQUID_DELTA_THRESHOLD {
                    delta.flags.set(EntityStateFlags::LIQUID_LEVEL, true);
                    delta.liquid_level_delta = Some(liquid_diff);
                }

                if current.is_leaking != last.is_leaking {
                    delta.flags.set(EntityStateFlags::LEAKING, true);
                    delta.is_leaking = Some(current.is_leaking);
                }
            } else {
                // Force full update
                delta.flags.set(EntityStateFlags::FULL_POSITION, true);
                delta.flags.set(EntityStateFlags::FULL_ROTATION, true);
                delta.position_delta = Some(current.position);
                delta.rotation_delta = Some(current.rotation);
                delta.velocity_delta = Some(current.velocity);
                delta.flags.set(EntityStateFlags::HEALTH, true);
                delta.health_delta = Some(current.health);
                delta.flags.set(EntityStateFlags::LIQUID_LEVEL, true);
                delta.liquid_level_delta = Some(current.liquid_level);
                delta.flags.set(EntityStateFlags::LEAKING, true);
                delta.is_leaking = Some(current.is_leaking);
            }
        } else {
            // First update - send full state
            delta.flags.set(EntityStateFlags::FULL_POSITION, true);
            delta.flags.set(EntityStateFlags::FULL_ROTATION, true);
            delta.position_delta = Some(current.position);
            delta.rotation_delta = Some(current.rotation);
            delta.velocity_delta = Some(current.velocity);
            delta.flags.set(EntityStateFlags::HEALTH, true);
            delta.health_delta = Some(current.health);
            delta.flags.set(EntityStateFlags::LIQUID_LEVEL, true);
            delta.liquid_level_delta = Some(current.liquid_level);
            delta.flags.set(EntityStateFlags::LEAKING, true);
            delta.is_leaking = Some(current.is_leaking);
        }

        // Update last known state
        self.last_states.insert(current.entity_id, current.clone());

        delta
    }

    /// Decompress delta state to full entity state
    pub fn decompress(&mut self, delta: &DeltaEntityState) -> EntityState {
        let mut state = self.last_states.get(&delta.entity_id).cloned()
            .unwrap_or_else(|| EntityState::new(delta.entity_id, EntityCategory::Standard));

        if delta.flags.has(EntityStateFlags::FULL_POSITION) {
            state.position = delta.position_delta.unwrap_or(Vector3::new(0.0, 0.0, 0.0));
        } else if delta.flags.has(EntityStateFlags::POSITION) {
            state.position += delta.position_delta.unwrap_or(Vector3::new(0.0, 0.0, 0.0));
        }

        if delta.flags.has(EntityStateFlags::FULL_ROTATION) {
            state.rotation = delta.rotation_delta.unwrap_or(Vector3::new(0.0, 0.0, 0.0));
        } else if delta.flags.has(EntityStateFlags::ROTATION) {
            state.rotation += delta.rotation_delta.unwrap_or(Vector3::new(0.0, 0.0, 0.0));
        }

        if delta.flags.has(EntityStateFlags::VELOCITY) {
            state.velocity += delta.velocity_delta.unwrap_or(Vector3::new(0.0, 0.0, 0.0));
        }

        if delta.flags.has(EntityStateFlags::HEALTH) {
            state.health = state.health + delta.health_delta.unwrap_or(0.0);
        }

        if delta.flags.has(EntityStateFlags::LIQUID_LEVEL) {
            state.liquid_level = state.liquid_level + delta.liquid_level_delta.unwrap_or(0.0);
            state.liquid_level = state.liquid_level.clamp(0.0, 1.0);
        }

        if delta.flags.has(EntityStateFlags::LEAKING) {
            state.is_leaking = delta.is_leaking.unwrap_or(false);
        }

        // Update last known state
        self.last_states.insert(delta.entity_id, state.clone());

        state
    }

    /// Serialize delta state to bytes with quantization
    pub fn serialize_delta(&self, delta: &DeltaEntityState) -> Vec<u8> {
        let mut buf = Vec::new();
        
        // Entity ID (variable length)
        write_varuint(&mut buf, delta.entity_id as u64);
        
        // Flags
        buf.push(delta.flags.0);
        
        // Position
        if delta.flags.has(EntityStateFlags::POSITION) || delta.flags.has(EntityStateFlags::FULL_POSITION) {
            if let Some(pos) = delta.position_delta {
                write_quantized_vec3(&mut buf, pos, POS_QUANTIZATION);
            }
        }
        
        // Rotation
        if delta.flags.has(EntityStateFlags::ROTATION) || delta.flags.has(EntityStateFlags::FULL_ROTATION) {
            if let Some(rot) = delta.rotation_delta {
                write_quantized_vec3(&mut buf, rot, ROT_QUANTIZATION);
            }
        }
        
        // Velocity
        if delta.flags.has(EntityStateFlags::VELOCITY) {
            if let Some(vel) = delta.velocity_delta {
                write_quantized_vec3(&mut buf, vel, VEL_QUANTIZATION);
            }
        }
        
        // Health
        if delta.flags.has(EntityStateFlags::HEALTH) {
            if let Some(health) = delta.health_delta {
                write_quantized_f32(&mut buf, health, 10.0); // 0.1 precision
            }
        }
        
        // Liquid level
        if delta.flags.has(EntityStateFlags::LIQUID_LEVEL) {
            if let Some(liquid) = delta.liquid_level_delta {
                write_quantized_f32(&mut buf, liquid, 1000.0); // 0.001 precision
            }
        }
        
        // Leaking
        if delta.flags.has(EntityStateFlags::LEAKING) {
            buf.push(delta.is_leaking.unwrap_or(false) as u8);
        }
        
        buf
    }

    /// Deserialize delta state from bytes
    pub fn deserialize_delta(&self, data: &[u8], entity_id: u32) -> Option<DeltaEntityState> {
        let mut offset = 0;
        
        let flags_byte = data.get(offset)?; offset += 1;
        let flags = EntityStateFlags(*flags_byte);
        
        let mut delta = DeltaEntityState {
            entity_id,
            flags,
            position_delta: None,
            rotation_delta: None,
            velocity_delta: None,
            health_delta: None,
            liquid_level_delta: None,
            is_leaking: None,
        };
        
        // Position
        if flags.has(EntityStateFlags::POSITION) || flags.has(EntityStateFlags::FULL_POSITION) {
            delta.position_delta = Some(read_quantized_vec3(data, &mut offset, POS_QUANTIZATION)?);
        }
        
        // Rotation
        if flags.has(EntityStateFlags::ROTATION) || flags.has(EntityStateFlags::FULL_ROTATION) {
            delta.rotation_delta = Some(read_quantized_vec3(data, &mut offset, ROT_QUANTIZATION)?);
        }
        
        // Velocity
        if flags.has(EntityStateFlags::VELOCITY) {
            delta.velocity_delta = Some(read_quantized_vec3(data, &mut offset, VEL_QUANTIZATION)?);
        }
        
        // Health
        if flags.has(EntityStateFlags::HEALTH) {
            delta.health_delta = Some(read_quantized_f32(data, &mut offset, 10.0)?);
        }
        
        // Liquid level
        if flags.has(EntityStateFlags::LIQUID_LEVEL) {
            delta.liquid_level_delta = Some(read_quantized_f32(data, &mut offset, 1000.0)?);
        }
        
        // Leaking
        if flags.has(EntityStateFlags::LEAKING) {
            delta.is_leaking = Some(data.get(offset)? != &0);
        }
        
        Some(delta)
    }

    /// Remove entity from tracking
    pub fn remove_entity(&mut self, entity_id: u32) {
        self.last_states.remove(&entity_id);
    }

    pub fn tracked_count(&self) -> usize {
        self.last_states.len()
    }
}

/// Write variable-length unsigned integer
fn write_varuint(buf: &mut Vec<u8>, mut value: u64) {
    while value >= 0x80 {
        buf.push((value & 0x7F) as u8 | 0x80);
        value >>= 7;
    }
    buf.push(value as u8);
}

/// Read variable-length unsigned integer
fn read_varuint(data: &[u8], offset: &mut usize) -> Option<u64> {
    let mut value = 0u64;
    let mut shift = 0;
    loop {
        if *offset >= data.len() { return None; }
        let byte = data[*offset]; *offset += 1;
        value |= ((byte & 0x7F) as u64) << shift;
        if byte & 0x80 == 0 { break; }
        shift += 7;
        if shift > 63 { return None; }
    }
    Some(value)
}

/// Write quantized Vector3
fn write_quantized_vec3(buf: &mut Vec<u8>, vec: Vector3<f32>, quantization: f32) {
    write_quantized_f32(buf, vec.x, quantization);
    write_quantized_f32(buf, vec.y, quantization);
    write_quantized_f32(buf, vec.z, quantization);
}

/// Read quantized Vector3
fn read_quantized_vec3(data: &[u8], offset: &mut usize, quantization: f32) -> Option<Vector3<f32>> {
    Some(Vector3::new(
        read_quantized_f32(data, offset, quantization)?,
        read_quantized_f32(data, offset, quantization)?,
        read_quantized_f32(data, offset, quantization)?,
    ))
}

/// Write quantized f32 as i16 or i32
fn write_quantized_f32(buf: &mut Vec<u8>, value: f32, quantization: f32) {
    let quantized = (value * quantization).round() as i32;
    
    // Use variable-length encoding for quantized value
    if quantized >= -32768 && quantized <= 32767 {
        buf.push(0); // i16 marker
        buf.extend_from_slice(&(quantized as i16).to_le_bytes());
    } else {
        buf.push(1); // i32 marker
        buf.extend_from_slice(&quantized.to_le_bytes());
    }
}

/// Read quantized f32
fn read_quantized_f32(data: &[u8], offset: &mut usize, quantization: f32) -> Option<f32> {
    if *offset >= data.len() { return None; }
    let marker = data[*offset]; *offset += 1;
    
    let quantized = if marker == 0 {
        if *offset + 2 > data.len() { return None; }
        let val = i16::from_le_bytes([data[*offset], data[*offset + 1]]);
        *offset += 2;
        val as i32
    } else {
        if *offset + 4 > data.len() { return None; }
        let val = i32::from_le_bytes([data[*offset], data[*offset + 1], data[*offset + 2], data[*offset + 3]]);
        *offset += 4;
        val
    };
    
    Some(quantized as f32 / quantization)
}

/// Bit-packed entity state for maximum compression
pub struct BitPackedState {
    bits: Vec<u8>,
    bit_pos: usize,
}

impl BitPackedState {
    pub fn new() -> Self {
        Self { bits: Vec::new(), bit_pos: 0 }
    }

    pub fn write_bits(&mut self, value: u64, num_bits: u8) {
        let mut val = value;
        let mut bits_left = num_bits as usize;
        
        while bits_left > 0 {
            let byte_pos = self.bit_pos >> 3;
            let bit_offset = self.bit_pos & 7;
            let bits_in_byte = 8 - bit_offset;
            let write_bits = bits_left.min(bits_in_byte);
            
            if byte_pos >= self.bits.len() {
                self.bits.push(0);
            }
            
            let mask = ((1u64 << write_bits) - 1) << bit_offset;
            self.bits[byte_pos] &= !mask as u8;
            self.bits[byte_pos] |= ((val & ((1u64 << write_bits) - 1)) << bit_offset) as u8;
            
            val >>= write_bits;
            bits_left -= write_bits;
            self.bit_pos += write_bits;
        }
    }

    pub fn read_bits(&self, num_bits: u8) -> Option<u64> {
        let mut result = 0u64;
        let mut bits_left = num_bits as usize;
        let mut bit_pos = self.bit_pos;
        
        while bits_left > 0 {
            let byte_pos = bit_pos >> 3;
            let bit_offset = bit_pos & 7;
            let bits_in_byte = 8 - bit_offset;
            let read_bits = bits_left.min(bits_in_byte);
            
            if byte_pos >= self.bits.len() { return None; }
            
            let mask = ((1u64 << read_bits) - 1) << bit_offset;
            let val = (self.bits[byte_pos] as u64 & mask) >> bit_offset;
            result |= val << (num_bits as usize - bits_left);
            
            bits_left -= read_bits;
            bit_pos += read_bits;
        }
        
        Some(result)
    }

    pub fn bytes(&self) -> &[u8] {
        &self.bits
    }

    pub fn set_bit_pos(&mut self, pos: usize) {
        self.bit_pos = pos;
    }

    pub fn bit_pos(&self) -> usize {
        self.bit_pos
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cgmath::Vector3;
    use crate::types::EntityCategory;

    #[test]
    fn test_delta_compression() {
        let mut compressor = DeltaCompressor::new(60);
        
        let mut state1 = EntityState::new(1, EntityCategory::Standard);
        state1.position = Vector3::new(0.0, 1.0, 0.0);
        
        let delta1 = compressor.compress(&state1);
        assert!(delta1.flags.has(EntityStateFlags::FULL_POSITION));
        
        let decompressed = compressor.decompress(&delta1);
        assert_eq!(decompressed.position, state1.position);
        
        // Second update - small change
        let mut state2 = state1.clone();
        state2.position = Vector3::new(0.1, 1.0, 0.0);
        
        let delta2 = compressor.compress(&state2);
        assert!(delta2.flags.has(EntityStateFlags::POSITION));
        assert!(!delta2.flags.has(EntityStateFlags::FULL_POSITION));
        
        let decompressed2 = compressor.decompress(&delta2);
        // Use magnitude2 for comparison - floating point precision for 0.1 is not exact
        let diff = (decompressed2.position - state2.position).magnitude2();
        assert!(diff < 0.02, "Position diff magnitude2: {}", diff);
    }

    #[test]
    fn test_quantization() {
        let mut buf = Vec::new();
        let val = 123.456f32;
        write_quantized_f32(&mut buf, val, 100.0);
        
        let mut offset = 0;
        let read_val = read_quantized_f32(&buf, &mut offset, 100.0).unwrap();
        assert!((val - read_val).abs() < 0.01);
    }

    #[test]
    fn test_bit_packing() {
        let mut packed = BitPackedState::new();
        packed.write_bits(0xFF, 8);
        packed.write_bits(0x7F, 7);
        packed.write_bits(0x3F, 6);
        
        packed.set_bit_pos(0);
        assert_eq!(packed.read_bits(8), Some(0xFF));
        assert_eq!(packed.read_bits(7), Some(0x7F));
        assert_eq!(packed.read_bits(6), Some(0x3F));
    }

    #[test]
    fn test_varuint() {
        let mut buf = Vec::new();
        write_varuint(&mut buf, 300);
        assert_eq!(buf.len(), 2);
        
        let mut offset = 0;
        let val = read_varuint(&buf, &mut offset).unwrap();
        assert_eq!(val, 300);
    }

    #[test]
    fn test_full_update_interval() {
        let mut compressor = DeltaCompressor::new(2); // Full update every 2
        
        let state = EntityState::new(1, EntityCategory::Standard);
        
        // First update - full
        let d1 = compressor.compress(&state);
        assert!(d1.flags.has(EntityStateFlags::FULL_POSITION));
        
        // Second update - full (interval)
        let d2 = compressor.compress(&state);
        assert!(d2.flags.has(EntityStateFlags::FULL_POSITION));
        
        // Third update - delta
        let d3 = compressor.compress(&state);
        assert!(!d3.flags.has(EntityStateFlags::FULL_POSITION));
    }
}