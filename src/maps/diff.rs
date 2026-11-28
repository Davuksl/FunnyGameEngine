use super::layout::MapLayoutData;
use std::collections::HashMap;

#[derive(Debug,Clone,PartialEq,Eq)]
pub enum MapChange { MapRenamed{before:String,after:String}, Added{ name:String }, Removed{ name:String }, Modified{ name:String, fields:Vec<&'static str> } }
#[derive(Debug,Clone,Copy,Default,PartialEq,Eq)]
pub struct MapDiffSummary { pub added:usize,pub removed:usize,pub modified:usize }
impl MapDiffSummary { pub fn from_changes(changes:&[MapChange])->Self{let mut summary=Self::default();for change in changes{match change{MapChange::Added{..}=>summary.added+=1,MapChange::Removed{..}=>summary.removed+=1,MapChange::Modified{..}=>summary.modified+=1}}summary}pub fn is_empty(self)->bool{self.added==0&&self.removed==0&&self.modified==0} }

/// Compare layouts by case-insensitive entity name and produce stable output
/// ordering for an editor's unsaved-change preview.
pub fn diff_maps(before:&MapLayoutData,after:&MapLayoutData)->Vec<MapChange>{
    let left:HashMap<String,_>=before.entities.iter().map(|e|(e.name.to_lowercase(),e)).collect();
    let right:HashMap<String,_>=after.entities.iter().map(|e|(e.name.to_lowercase(),e)).collect();
    let mut changes=Vec::new();if before.name!=after.name{changes.push(MapChange::MapRenamed{before:before.name.clone(),after:after.name.clone()});}
    for (key,e) in &right{match left.get(key){None=>changes.push(MapChange::Added{name:e.name.clone()}),Some(old)=>{let mut fields=Vec::new();if old.id!=e.id{fields.push("id");}if old.kind!=e.kind{fields.push("kind");}if old.tags!=e.tags{fields.push("tags");}if old.position!=e.position{fields.push("position");}if old.rotation!=e.rotation{fields.push("rotation");}if old.scale!=e.scale{fields.push("scale");}if old.color!=e.color{fields.push("color");}if !fields.is_empty(){changes.push(MapChange::Modified{name:e.name.clone(),fields});}}}}
    for(key,e)in &left{if !right.contains_key(key){changes.push(MapChange::Removed{name:e.name.clone()});}}
    changes.sort_by(|a,b|change_key(a).cmp(change_key(b)));changes
}
fn change_key(change:&MapChange)->&str{match change{MapChange::MapRenamed{after,..}=>after,MapChange::Added{name}|MapChange::Removed{name}|MapChange::Modified{name,..}=>name}}

#[cfg(test)]mod tests{use super::*;use crate::maps::layout::MapEntityData;fn entity(name:&str,x:f32)->MapEntityData{MapEntityData{id:1,name:name.into(),kind:"standard".into(),tags:Vec::new(),position:[x,0.0,0.0],rotation:[0.0;3],scale:[1.0;3],color:[1.0;4]}}
#[test]fn diff_reports_added_removed_and_changed_fields_deterministically(){let before=MapLayoutData{schema_version:1,name:"map".into(),entities:vec![entity("keep",0.0),entity("gone",0.0)]};let after=MapLayoutData{schema_version:1,name:"map".into(),entities:vec![entity("Keep",2.0),entity("new",0.0)]};let diff=diff_maps(&before,&after);assert_eq!(diff,vec![MapChange::Modified{name:"Keep".into(),fields:vec!["position"]},MapChange::Added{name:"new".into()},MapChange::Removed{name:"gone".into()}]);assert_eq!(MapDiffSummary::from_changes(&diff),MapDiffSummary{added:1,removed:1,modified:1});assert!(!MapDiffSummary::from_changes(&diff).is_empty());}
#[test]fn diff_includes_map_rename(){let before=MapLayoutData{schema_version:1,name:"old".into(),entities:vec![]};let after=MapLayoutData{schema_version:1,name:"new".into(),entities:vec![]};assert_eq!(diff_maps(&before,&after),vec![MapChange::MapRenamed{before:"old".into(),after:"new".into()}]);}}
