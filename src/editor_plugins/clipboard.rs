use crate::maps::layout::{MapEntityData,MapLayoutData};

pub const CLIPBOARD_VERSION:u32=1;
#[derive(Debug,Clone,PartialEq)]pub struct EntityClipboard{pub version:u32,pub entities:Vec<MapEntityData>}
impl EntityClipboard{
 pub fn copy(layout:&MapLayoutData,ids:&std::collections::BTreeSet<u64>)->Self{Self{version:CLIPBOARD_VERSION,entities:layout.entities.iter().filter(|entity|ids.contains(&entity.id)).cloned().collect()}}
 pub fn to_json(&self)->String{MapLayoutData{schema_version:1,name:"__clipboard__".into(),entities:self.entities.clone()}.to_json()}
 pub fn from_json(input:&str)->Result<Self,&'static str>{let layout=MapLayoutData::from_json(input).map_err(|_|"invalid clipboard JSON")?;if layout.name!="__clipboard__"{return Err("invalid clipboard document")};if layout.schema_version!=1{return Err("unsupported layout schema")};Ok(Self{version:CLIPBOARD_VERSION,entities:layout.entities})}
 pub fn paste_into(&self,layout:&mut MapLayoutData)->Result<usize,&'static str>{if self.version!=CLIPBOARD_VERSION{return Err("unsupported clipboard version")}let report=layout.merge_entities(self.entities.clone());Ok(self.entities.len().saturating_sub(report.id_remap.len()))}
}
#[cfg(test)]mod tests{use super::*;#[test]fn clipboard_round_trip_and_paste_resolve_collisions(){let entity=MapEntityData{id:1,name:"crate".into(),kind:"crate".into(),tags:vec!["physics".into()],position:[0.0;3],rotation:[0.0;3],scale:[1.0;3],color:[1.0;4]};let source=MapLayoutData{schema_version:1,name:"source".into(),entities:vec![entity.clone()]};let clipboard=EntityClipboard::copy(&source,&[1].into_iter().collect());let decoded=EntityClipboard::from_json(&clipboard.to_json()).unwrap();let mut target=source.clone();assert_eq!(decoded.paste_into(&mut target),Ok(1));assert_eq!(target.entities.len(),2);assert_eq!(target.entities[1].name,"crate_2");assert_eq!(target.entities[1].tags,vec!["physics"]);}
#[test]fn empty_selection_pastes_nothing(){let layout=MapLayoutData{schema_version:1,name:"scene".into(),entities:vec![]};let clipboard=EntityClipboard::copy(&layout,&Default::default());let mut target=layout;assert_eq!(clipboard.paste_into(&mut target),Ok(0));assert!(target.entities.is_empty());}}
