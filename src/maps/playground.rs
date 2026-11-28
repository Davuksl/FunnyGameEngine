use crate::model::{Entity, EntityType};
use cgmath::Vector3;
use crate::types::MapGenerator;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlaygroundPreset { CratePyramid, RagdollDropPoints, LiquidBottleCluster }

pub fn spawn_preset(preset: PlaygroundPreset, origin: Vector3<f32>) -> Vec<Entity> {
    match preset {
        PlaygroundPreset::CratePyramid => { let mut out=Vec::new();let mut row=0;for y in 0..4 { for x in 0..(4-y) { out.push(Entity::new_with_type(&format!("Preset_Crate_{row}"),origin+Vector3::new((x as f32-(3-y) as f32/2.0)*1.2,0.6+y as f32*1.2,0.0),Vector3::new(0.55,0.55,0.55),[0.72,0.52,0.35,1.0],EntityType::DestructibleCrate));row+=1; }} out },
        PlaygroundPreset::RagdollDropPoints => (0..5).map(|i|Entity::new_with_type(&format!("Ragdoll_Drop_{}",i+1),origin+Vector3::new(i as f32*2.0,8.0,0.0),Vector3::new(0.4,0.8,0.4),[0.25,0.45,0.9,1.0],EntityType::RagdollBone)).collect(),
        PlaygroundPreset::LiquidBottleCluster => (0..9).map(|i|Entity::new_with_type(&format!("Liquid_Bottle_{}",i+1),origin+Vector3::new((i%3) as f32*0.9,0.8,(i/3) as f32*0.9),Vector3::new(0.3,0.7,0.3),[0.25,0.8,0.95,0.82],EntityType::WaterBottle)).collect(),
    }
}
pub struct PlaygroundMap;
impl MapGenerator for PlaygroundMap { fn map_name(&self)->&'static str { "GM Construct Playground" } fn build_dimensions(&self)->(f32,f32){(56.0,56.0)} }

#[cfg(test)] mod tests { use super::*; #[test] fn presets_have_expected_counts_and_categories(){let o=Vector3::new(0.0,0.0,0.0);let crates=spawn_preset(PlaygroundPreset::CratePyramid,o);assert_eq!(crates.len(),10);assert!(crates.iter().all(|e|e.entity_type==EntityType::DestructibleCrate));assert_eq!(spawn_preset(PlaygroundPreset::RagdollDropPoints,o).len(),5);assert_eq!(spawn_preset(PlaygroundPreset::LiquidBottleCluster,o).len(),9);} }
