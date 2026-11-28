use super::layout::{MapLayoutData,MapLayoutError};
use std::collections::BTreeMap;

/// Named, in-memory layout collection for editor tabs and quick snapshots.
#[derive(Debug,Clone,Default)]pub struct MapLayoutStore{layouts:BTreeMap<String,MapLayoutData>}
impl MapLayoutStore{
 pub fn save(&mut self,layout:MapLayoutData)->Result<(),MapLayoutError>{let issues=layout.validate();if !issues.is_empty(){return Err(MapLayoutError::InvalidValue)}let key=layout.name.to_lowercase();self.layouts.insert(key,layout);Ok(())}
 pub fn get(&self,name:&str)->Option<&MapLayoutData>{self.layouts.get(&name.trim().to_lowercase())}
 pub fn remove(&mut self,name:&str)->Option<MapLayoutData>{self.layouts.remove(&name.trim().to_lowercase())}
 pub fn names(&self)->impl Iterator<Item=&str>{self.layouts.values().map(|layout|layout.name.as_str())}
 pub fn len(&self)->usize{self.layouts.len()}
 pub fn is_empty(&self)->bool{self.layouts.is_empty()}
 pub fn save_json(&mut self,json:&str)->Result<(),MapLayoutError>{let layout=MapLayoutData::from_json(json)?.migrate_to_current()?;self.save(layout)}
}
#[cfg(test)]mod tests{use super::*;#[test]fn store_saves_replaces_lists_and_removes_case_insensitively(){let mut store=MapLayoutStore::default();store.save(MapLayoutData{schema_version:1,name:"Workshop".into(),entities:vec![]}).unwrap();store.save(MapLayoutData{schema_version:1,name:"workshop".into(),entities:vec![]}).unwrap();assert_eq!(store.len(),1);assert!(store.get("WORKSHOP").is_some());assert_eq!(store.names().collect::<Vec<_>>(),vec!["workshop"]);assert!(store.remove(" Workshop ").is_some());assert!(store.is_empty());}
#[test]fn invalid_layouts_are_not_stored(){let mut store=MapLayoutStore::default();assert_eq!(store.save(MapLayoutData{schema_version:1,name:"".into(),entities:vec![]}),Err(MapLayoutError::InvalidValue));assert!(store.is_empty());}}
