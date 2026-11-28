use cgmath::Vector3;
#[derive(Debug,Clone,PartialEq)] pub struct VelocityVector { pub entity_index:usize,pub origin:Vector3<f32>,pub velocity:Vector3<f32> }
#[derive(Debug,Clone,PartialEq,Eq)] pub struct JointLink { pub body_a:usize,pub body_b:usize }
#[derive(Debug,Clone,Default,PartialEq)] pub struct PhysicsDebugData { pub velocities:Vec<VelocityVector>,pub joints:Vec<JointLink> }
impl PhysicsDebugData { pub fn ui(&self,ui:&mut egui::Ui){ui.label(format!("Velocity vectors: {}",self.velocities.len()));for v in &self.velocities{ui.label(format!("Entity {} @ [{:.1}, {:.1}, {:.1}] → [{:.2}, {:.2}, {:.2}]",v.entity_index,v.origin.x,v.origin.y,v.origin.z,v.velocity.x,v.velocity.y,v.velocity.z));}ui.separator();ui.label(format!("Joint connections: {}",self.joints.len()));for j in &self.joints{ui.label(format!("Body {} ↔ Body {}",j.body_a,j.body_b));}} }
