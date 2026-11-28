use crate::model::{Entity, EntityType};
use cgmath::Vector3;
use crate::types::MapGenerator;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlaygroundPreset { CratePyramid, RagdollDropPoints, LiquidBottleCluster, RampObstacleCourse }

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PresetDescriptor { pub id: &'static str, pub label: &'static str, pub preset: PlaygroundPreset }

pub const PRESET_CATALOG: [PresetDescriptor; 4] = [
    PresetDescriptor { id: "crate-pyramid", label: "Crate Pyramid", preset: PlaygroundPreset::CratePyramid },
    PresetDescriptor { id: "ragdoll-drops", label: "Ragdoll Drop Points", preset: PlaygroundPreset::RagdollDropPoints },
    PresetDescriptor { id: "liquid-cluster", label: "Liquid Bottle Cluster", preset: PlaygroundPreset::LiquidBottleCluster },
    PresetDescriptor { id: "ramp-obstacles", label: "Ramp Obstacle Course", preset: PlaygroundPreset::RampObstacleCourse },
];

pub fn preset_by_id(id: &str) -> Option<PlaygroundPreset> { PRESET_CATALOG.iter().find(|entry| entry.id == id).map(|entry| entry.preset) }

/// Spawn a preset with deterministic, collision-free entity names relative to
/// the scene's current contents. Existing names are never modified.
pub fn spawn_preset_unique(preset:PlaygroundPreset,origin:Vector3<f32>,existing_names:impl IntoIterator<Item=impl AsRef<str>>)->Vec<Entity>{
    let mut used:std::collections::HashSet<String>=existing_names.into_iter().map(|name|name.as_ref().to_lowercase()).collect();
    spawn_preset(preset,origin).into_iter().map(|mut entity|{let base=entity.name.clone();if used.contains(&base.to_lowercase()){let mut suffix=2;loop{let candidate=format!("{}_{}",base,suffix);if used.insert(candidate.to_lowercase()){entity.name=candidate;break}suffix+=1;}}else{used.insert(base.to_lowercase());}entity}).collect()
}
#[derive(Debug,Clone,Copy,PartialEq)]pub struct SpawnBounds{pub min:Vector3<f32>,pub max:Vector3<f32>}
impl SpawnBounds{
    pub fn is_valid(&self)->bool{[self.min.x,self.min.y,self.min.z,self.max.x,self.max.y,self.max.z].iter().all(|v|v.is_finite())&&self.min.x<=self.max.x&&self.min.y<=self.max.y&&self.min.z<=self.max.z}
    pub fn contains(&self,position:Vector3<f32>,scale:Vector3<f32>)->bool{
        if !self.is_valid()||![position.x,position.y,position.z,scale.x,scale.y,scale.z].iter().all(|v|v.is_finite()){return false}
        let radius=Vector3::new(scale.x.abs(),scale.y.abs(),scale.z.abs());
        position.x-radius.x>=self.min.x&&position.y-radius.y>=self.min.y&&position.z-radius.z>=self.min.z&&position.x+radius.x<=self.max.x&&position.y+radius.y<=self.max.y&&position.z+radius.z<=self.max.z
    }
}
#[derive(Debug,Clone,PartialEq)]pub struct PresetPreview{pub accepted:Vec<Entity>,pub rejected_names:Vec<String>}
impl PresetPreview{pub fn generated_count(&self)->usize{self.accepted.len()+self.rejected_names.len()}pub fn is_fully_placeable(&self)->bool{self.rejected_names.is_empty()}}
pub fn preview_preset(preset:PlaygroundPreset,origin:Vector3<f32>,bounds:SpawnBounds)->PresetPreview{
    let mut accepted=Vec::new();let mut rejected_names=Vec::new();
    for entity in spawn_preset(preset,origin){if bounds.contains(entity.position,entity.scale){accepted.push(entity)}else{rejected_names.push(entity.name)}}
    PresetPreview{accepted,rejected_names}
}
pub fn spawn_preset_bounded(preset:PlaygroundPreset,origin:Vector3<f32>,bounds:SpawnBounds)->Vec<Entity>{preview_preset(preset,origin,bounds).accepted}
#[derive(Debug,Clone,Copy,PartialEq,Eq)]pub struct PlacementSeed(pub u64);
/// Deterministic xorshift placement for repeatable test arenas and recordings.
pub fn spawn_random_crates(seed:PlacementSeed,count:usize,origin:Vector3<f32>,half_range:Vector3<f32>)->Vec<Entity>{let mut state=if seed.0==0{0x9E3779B97F4A7C15}else{seed.0};let mut next=||{state^=state<<13;state^=state>>7;state^=state<<17;(state>>40) as u32 as f32/(u32::MAX as f32)};let range=Vector3::new(half_range.x.abs(),half_range.y.abs(),half_range.z.abs());(0..count).map(|i|{let position=origin+Vector3::new((next()*2.0-1.0)*range.x,range.y+next()*range.y,(next()*2.0-1.0)*range.z);Entity::new_with_type(&format!("Random_Crate_{}",i+1),position,Vector3::new(0.55,0.55,0.55),[0.72,0.52,0.35,1.0],EntityType::DestructibleCrate)}).collect()}
#[derive(Debug,Clone,Copy,PartialEq)]pub struct CourseConfig{pub stair_count:usize,pub stair_width:f32,pub tread_depth:f32,pub rise:f32,pub ramp_length:f32,pub ramp_width:f32}
impl Default for CourseConfig{fn default()->Self{Self{stair_count:5,stair_width:2.0,tread_depth:0.5,rise:0.4,ramp_length:4.0,ramp_width:2.0}}}
pub fn build_course(origin:Vector3<f32>,config:CourseConfig)->Vec<Entity>{let count=config.stair_count.min(128);let width=config.stair_width.abs().max(0.1);let depth=config.tread_depth.abs().max(0.1);let rise=config.rise.abs().max(0.05);let ramp_length=config.ramp_length.abs().max(0.1);let ramp_width=config.ramp_width.abs().max(0.1);let mut entities=vec![Entity::new_with_type("Generated_Course_Ramp",origin+Vector3::new(0.0,rise*0.5,-(ramp_length+depth*count as f32)*0.5),Vector3::new(ramp_width*0.5,rise*0.5,ramp_length*0.5),[0.35,0.68,0.78,1.0],EntityType::Structure)];for index in 0..count{let height=rise*(index+1) as f32;entities.push(Entity::new_with_type(&format!("Generated_Course_Step_{}",index+1),origin+Vector3::new(0.0,height*0.5,index as f32*depth),Vector3::new(width*0.5,height*0.5,depth*0.5),[0.74,0.76,0.78,1.0],EntityType::Structure));}entities}

pub fn spawn_preset(preset: PlaygroundPreset, origin: Vector3<f32>) -> Vec<Entity> {
    match preset {
        PlaygroundPreset::CratePyramid => { let mut out=Vec::new();let mut row=0;for y in 0..4 { for x in 0..(4-y) { out.push(Entity::new_with_type(&format!("Preset_Crate_{row}"),origin+Vector3::new((x as f32-(3-y) as f32/2.0)*1.2,0.6+y as f32*1.2,0.0),Vector3::new(0.55,0.55,0.55),[0.72,0.52,0.35,1.0],EntityType::DestructibleCrate));row+=1; }} out },
        PlaygroundPreset::RagdollDropPoints => (0..5).map(|i|Entity::new_with_type(&format!("Ragdoll_Drop_{}",i+1),origin+Vector3::new(i as f32*2.0,8.0,0.0),Vector3::new(0.4,0.8,0.4),[0.25,0.45,0.9,1.0],EntityType::RagdollBone)).collect(),
        PlaygroundPreset::LiquidBottleCluster => (0..9).map(|i|Entity::new_with_type(&format!("Liquid_Bottle_{}",i+1),origin+Vector3::new((i%3) as f32*0.9,0.8,(i/3) as f32*0.9),Vector3::new(0.3,0.7,0.3),[0.25,0.8,0.95,0.82],EntityType::WaterBottle)).collect(),
        PlaygroundPreset::RampObstacleCourse => {
            let mut course = Vec::new();
            course.push(Entity::new_with_type("Course_Approach_Ramp", origin + Vector3::new(0.0, 0.65, -5.0), Vector3::new(2.0, 0.25, 4.0), [0.35, 0.68, 0.78, 1.0], EntityType::Structure));
            for i in 0..3 { course.push(Entity::new_with_type(&format!("Course_Hurdle_{}", i + 1), origin + Vector3::new(if i % 2 == 0 { -1.0 } else { 1.0 }, 0.45 + i as f32 * 0.15, -1.0 + i as f32 * 2.0), Vector3::new(0.35, 0.45 + i as f32 * 0.15, 0.35), [0.88, 0.56, 0.32, 1.0], EntityType::Structure)); }
            for i in 0..4 { course.push(Entity::new_with_type(&format!("Course_Stair_{}", i + 1), origin + Vector3::new(0.0, 0.2 + i as f32 * 0.4, 3.0 + i as f32 * 0.8), Vector3::new(2.0, 0.2 + i as f32 * 0.2, 0.45), [0.74, 0.76, 0.78, 1.0], EntityType::Structure)); }
            course
        }
    }
}
pub struct PlaygroundMap;
impl MapGenerator for PlaygroundMap { fn map_name(&self)->&'static str { "GM Construct Playground" } fn build_dimensions(&self)->(f32,f32){(56.0,56.0)} }

#[cfg(test)] mod tests { use super::*; #[test] fn presets_have_expected_counts_and_categories(){let o=Vector3::new(0.0,0.0,0.0);let crates=spawn_preset(PlaygroundPreset::CratePyramid,o);assert_eq!(crates.len(),10);assert!(crates.iter().all(|e|e.entity_type==EntityType::DestructibleCrate));assert_eq!(spawn_preset(PlaygroundPreset::RagdollDropPoints,o).len(),5);assert_eq!(spawn_preset(PlaygroundPreset::LiquidBottleCluster,o).len(),9);} #[test] fn obstacle_course_contains_ramp_hurdles_and_stairs(){let course=spawn_preset(PlaygroundPreset::RampObstacleCourse,Vector3::new(0.0,0.0,0.0));assert_eq!(course.len(),8);assert!(course.iter().any(|e|e.name.contains("Ramp")));assert!(course.iter().any(|e|e.name.contains("Hurdle")));assert!(course.iter().any(|e|e.name.contains("Stair")));} #[test] fn catalog_ids_are_unique_and_resolvable(){let mut ids=PRESET_CATALOG.iter().map(|d|d.id).collect::<Vec<_>>();ids.sort_unstable();ids.dedup();assert_eq!(ids.len(),PRESET_CATALOG.len());for descriptor in PRESET_CATALOG{assert_eq!(preset_by_id(descriptor.id),Some(descriptor.preset));}assert_eq!(preset_by_id("missing"),None);} #[test] fn repeated_spawns_get_unique_names_without_renaming_existing_entities(){let spawned=spawn_preset_unique(PlaygroundPreset::CratePyramid,Vector3::new(0.0,0.0,0.0),["Preset_Crate_0","Preset_Crate_0_2"]);assert_eq!(spawned[0].name,"Preset_Crate_0_3");let mut names=spawned.iter().map(|e|e.name.to_lowercase()).collect::<Vec<_>>();names.sort();names.dedup();assert_eq!(names.len(),spawned.len());} #[test] fn bounded_spawns_reject_out_of_bounds_props(){let bounds=SpawnBounds{min:Vector3::new(-2.0,0.0,-2.0),max:Vector3::new(2.0,5.0,2.0)};let inside=spawn_preset_bounded(PlaygroundPreset::CratePyramid,Vector3::new(0.0,0.0,0.0),bounds);assert!(inside.len()<10);assert!(inside.iter().all(|e|bounds.contains(e.position,e.scale)));} #[test] fn seeded_random_crates_are_reproducible_and_bounded(){let origin=Vector3::new(1.0,0.0,-2.0);let range=Vector3::new(5.0,4.0,3.0);let a=spawn_random_crates(PlacementSeed(42),12,origin,range);let b=spawn_random_crates(PlacementSeed(42),12,origin,range);assert_eq!(a.iter().map(|e|e.position).collect::<Vec<_>>(),b.iter().map(|e|e.position).collect::<Vec<_>>());assert!(a.iter().all(|e|e.position.x>=-4.0&&e.position.x<=6.0&&e.position.y>=4.0&&e.position.y<=8.0&&e.position.z>=-5.0&&e.position.z<=1.0));} #[test] fn course_builder_respects_count_and_spacing(){let config=CourseConfig{stair_count:3,stair_width:4.0,tread_depth:0.8,rise:0.5,ramp_length:5.0,ramp_width:3.0};let course=build_course(Vector3::new(0.0,0.0,0.0),config);assert_eq!(course.len(),4);assert_eq!(course[1].scale.x,2.0);assert_eq!(course[2].position.y-course[1].position.y,0.5);}
 #[test] fn preview_reports_all_out_of_bounds_objects(){let bounds=SpawnBounds{min:Vector3::new(-1.0,0.0,-1.0),max:Vector3::new(1.0,2.0,1.0)};let preview=preview_preset(PlaygroundPreset::CratePyramid,Vector3::new(0.0,0.0,0.0),bounds);assert_eq!(preview.generated_count(),10);assert!(!preview.is_fully_placeable());assert!(preview.accepted.iter().all(|entity|bounds.contains(entity.position,entity.scale)));assert_eq!(preview.rejected_names.len()+preview.accepted.len(),10);}
 #[test] fn invalid_bounds_reject_every_entity_without_panicking(){let bounds=SpawnBounds{min:Vector3::new(1.0,0.0,0.0),max:Vector3::new(-1.0,1.0,1.0)};let preview=preview_preset(PlaygroundPreset::LiquidBottleCluster,Vector3::new(0.0,0.0,0.0),bounds);assert_eq!(preview.accepted.len(),0);assert_eq!(preview.rejected_names.len(),9);} }
