use cgmath::Vector3;

pub fn snap_scalar(value:f32,step:f32)->f32{if !value.is_finite()||!step.is_finite()||step<=0.0{return value}let snapped=(value/step).round()*step;if snapped.is_finite(){snapped}else{value}}
pub fn snap_vector(value:Vector3<f32>,step:Vector3<f32>)->Vector3<f32>{Vector3::new(snap_scalar(value.x,step.x),snap_scalar(value.y,step.y),snap_scalar(value.z,step.z))}
#[derive(Debug,Clone,Copy,PartialEq)]pub struct SnapSettings{pub translation:Vector3<f32>,pub rotation_degrees:Vector3<f32>}
impl Default for SnapSettings{fn default()->Self{Self{translation:Vector3::new(0.5,0.5,0.5),rotation_degrees:Vector3::new(15.0,15.0,15.0)}}}
impl SnapSettings{pub fn snap_position(&self,value:Vector3<f32>)->Vector3<f32>{snap_vector(value,self.translation)}pub fn snap_rotation(&self,value:Vector3<f32>)->Vector3<f32>{snap_vector(value,self.rotation_degrees)}}

#[cfg(test)]mod tests{use super::*;#[test]fn snaps_each_axis_to_its_own_increment(){assert_eq!(snap_vector(Vector3::new(1.24,2.6,-1.1),Vector3::new(0.5,1.0,0.25)),Vector3::new(1.0,3.0,-1.0));}
#[test]fn invalid_steps_and_values_are_left_unchanged(){assert_eq!(snap_scalar(2.3,0.0),2.3);assert_eq!(snap_scalar(f32::INFINITY,1.0),f32::INFINITY);assert_eq!(snap_scalar(2.3,f32::NAN),2.3);}}
