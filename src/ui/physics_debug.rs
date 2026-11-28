use cgmath::Vector3;
use crate::physics::RubikonPhysicsWorld;
#[derive(Debug,Clone,PartialEq)] pub struct VelocityVector { pub entity_index:usize,pub origin:Vector3<f32>,pub velocity:Vector3<f32> }
#[derive(Debug,Clone,PartialEq,Eq)] pub struct JointLink { pub body_a:usize,pub body_b:usize }
#[derive(Debug,Clone,Default,PartialEq)] pub struct PhysicsDebugData { pub velocities:Vec<VelocityVector>,pub joints:Vec<JointLink> }
impl PhysicsDebugData {
 pub fn from_world(world:&RubikonPhysicsWorld)->Self {
   let velocities=world.bodies.iter().enumerate().filter_map(|(index,body)|{let moving=body.velocity.magnitude2()>1.0e-8;if moving{Some(VelocityVector{entity_index:body.entity_index.unwrap_or(index),origin:body.position,velocity:body.velocity})}else{None}}).collect();
   let joints=world.ragdolls.iter().flat_map(|ragdoll|ragdoll.joints.iter()).filter(|joint|joint.body_a<world.bodies.len()&&joint.body_b<world.bodies.len()).map(|joint|JointLink{body_a:joint.body_a,body_b:joint.body_b}).collect();
   Self{velocities,joints}
 }
 pub fn ui(&self,ui:&mut egui::Ui){ui.label(format!("Velocity vectors: {}",self.velocities.len()));for v in &self.velocities{ui.label(format!("Entity {} @ [{:.1}, {:.1}, {:.1}] → [{:.2}, {:.2}, {:.2}]",v.entity_index,v.origin.x,v.origin.y,v.origin.z,v.velocity.x,v.velocity.y,v.velocity.z));}ui.separator();ui.label(format!("Joint connections: {}",self.joints.len()));for j in &self.joints{ui.label(format!("Body {} ↔ Body {}",j.body_a,j.body_b));}}
}
#[cfg(test)]mod tests{use super::*;use crate::physics::{JointConstraint,Ragdoll,RigidBody};#[test]fn world_snapshot_reports_motion_and_valid_joints(){let mut world=RubikonPhysicsWorld::new();let mut moving=RigidBody::new_box(Vector3::new(1.0,2.0,3.0),Vector3::new(0.5,0.5,0.5),1.0,Some(7));moving.velocity=Vector3::new(2.0,0.0,0.0);world.bodies.push(moving);world.bodies.push(RigidBody::new_box(Vector3::new(0.0,0.0,0.0),Vector3::new(1.0,1.0,1.0),1.0,Some(8)));world.ragdolls.push(Ragdoll{name:"test".into(),body_indices:vec![0,1],joints:vec![JointConstraint{body_a:0,body_b:1,target_dist:1.0,stiffness:1.0},JointConstraint{body_a:1,body_b:9,target_dist:1.0,stiffness:1.0}]});let data=PhysicsDebugData::from_world(&world);assert_eq!(data.velocities.len(),1);assert_eq!(data.velocities[0].entity_index,7);assert_eq!(data.joints,vec![JointLink{body_a:0,body_b:1}]);}}
