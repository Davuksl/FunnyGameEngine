use cgmath::Vector3;
use crate::types::TransformData;
#[derive(Debug,Clone,Copy,PartialEq,Eq)] pub enum GizmoMode { Translate, Rotate, Scale }
#[derive(Debug,Clone,Copy,PartialEq,Eq)] pub enum Axis { X,Y,Z }
#[derive(Debug,Clone,Copy,PartialEq)] pub struct TransformGizmo { pub mode:GizmoMode, pub active_axis:Option<Axis>, pub world_space:bool }
impl Default for TransformGizmo { fn default()->Self{Self{mode:GizmoMode::Translate,active_axis:None,world_space:true}} }
impl TransformGizmo {
 /// Apply a shared transform operation to a multi-selection. Scale factors are
 /// multiplicative and clamped above zero so entities cannot become singular.
 pub fn apply_many(&self, transforms:&mut [TransformData], delta:Vector3<f32>){for transform in transforms{match self.mode{GizmoMode::Translate=>transform.position+=delta,GizmoMode::Rotate=>transform.rotation+=delta,GizmoMode::Scale=>{transform.scale.x=(transform.scale.x*delta.x.max(0.01)).max(0.01);transform.scale.y=(transform.scale.y*delta.y.max(0.01)).max(0.01);transform.scale.z=(transform.scale.z*delta.z.max(0.01)).max(0.01);}}}}
 /// Convert horizontal pointer movement into a transform delta. Rotation uses
 /// degrees per pixel; translation and scale use their respective caller units.
 pub fn apply_drag(&self, position:&mut Vector3<f32>, rotation:&mut Vector3<f32>, scale:&mut Vector3<f32>, pixel_delta:f32, sensitivity:f32){if pixel_delta.is_finite()&&sensitivity.is_finite(){self.apply(position,rotation,scale,pixel_delta*sensitivity);}}
 pub fn apply(&self, position:&mut Vector3<f32>, rotation:&mut Vector3<f32>, scale:&mut Vector3<f32>, delta:f32){let axis=match self.active_axis{Some(Axis::X)=>Vector3::new(1.0,0.0,0.0),Some(Axis::Y)=>Vector3::new(0.0,1.0,0.0),Some(Axis::Z)=>Vector3::new(0.0,0.0,1.0),None=>return};match self.mode{GizmoMode::Translate=>*position+=axis*delta,GizmoMode::Rotate=>*rotation+=axis*delta,GizmoMode::Scale=>{let change=(1.0+delta).max(0.01);*scale=Vector3::new((scale.x+axis.x*(change-1.0)).max(0.01),(scale.y+axis.y*(change-1.0)).max(0.01),(scale.z+axis.z*(change-1.0)).max(0.01));}}}
 pub fn ui(&mut self,ui:&mut egui::Ui){ui.horizontal(|ui|{ui.selectable_value(&mut self.mode,GizmoMode::Translate,"Translate");ui.selectable_value(&mut self.mode,GizmoMode::Rotate,"Rotate");ui.selectable_value(&mut self.mode,GizmoMode::Scale,"Scale");});ui.horizontal(|ui|{for (axis,label) in [(Axis::X,"X"),(Axis::Y,"Y"),(Axis::Z,"Z")]{ui.selectable_value(&mut self.active_axis,Some(axis),label);}});ui.checkbox(&mut self.world_space,"World space");}
}
#[cfg(test)]mod tests{use super::*;#[test]fn selected_axis_applies_mode_delta(){let mut p=Vector3::new(0.0,0.0,0.0);let(mut r,mut s)=(p,Vector3::new(1.0,1.0,1.0));let mut g=TransformGizmo::default();g.active_axis=Some(Axis::X);g.apply(&mut p,&mut r,&mut s,2.0);assert_eq!(p.x,2.0);g.mode=GizmoMode::Scale;g.apply(&mut p,&mut r,&mut s,-2.0);assert_eq!(s.x,0.01);}
#[test]fn drag_sensitivity_scales_translation_and_rotation(){let mut p=Vector3::new(0.0,0.0,0.0);let(mut r,mut s)=(p,Vector3::new(1.0,1.0,1.0));let mut g=TransformGizmo::default();g.active_axis=Some(Axis::Z);g.apply_drag(&mut p,&mut r,&mut s,12.0,0.25);assert_eq!(p.z,3.0);g.mode=GizmoMode::Rotate;g.apply_drag(&mut p,&mut r,&mut s,4.0,2.0);assert_eq!(r.z,8.0);}
#[test]fn non_finite_drag_is_ignored(){let mut p=Vector3::new(1.0,2.0,3.0);let(mut r,mut s)=(p,Vector3::new(1.0,1.0,1.0));let mut g=TransformGizmo::default();g.active_axis=Some(Axis::Y);g.apply_drag(&mut p,&mut r,&mut s,f32::NAN,1.0);assert_eq!(p,Vector3::new(1.0,2.0,3.0));}
#[test]fn multi_selection_translation_and_scaling_are_consistent(){let mut items=vec![TransformData::default(),TransformData::default()];let mut gizmo=TransformGizmo::default();gizmo.apply_many(&mut items,Vector3::new(1.0,2.0,3.0));assert!(items.iter().all(|t|t.position==Vector3::new(1.0,2.0,3.0)));gizmo.mode=GizmoMode::Scale;gizmo.apply_many(&mut items,Vector3::new(2.0,0.5,1.5));assert!(items.iter().all(|t|t.scale==Vector3::new(2.0,0.5,1.5)));}}
