#[derive(Debug,Clone,Default,PartialEq,Eq)] pub struct HierarchyFilter { pub query:String, pub tag:String }
#[derive(Debug,Clone,PartialEq,Eq)] pub struct HierarchyEntry { pub entity_index:usize, pub name:String, pub tags:Vec<String> }
impl HierarchyEntry { pub fn new(entity_index:usize,name:impl Into<String>,tags:impl IntoIterator<Item=impl Into<String>>)->Self{Self{entity_index,name:name.into(),tags:tags.into_iter().map(Into::into).collect()}} }
impl HierarchyFilter {
 pub fn matches(&self,name:&str,tags:&[String])->bool{let q=self.query.trim();(q.is_empty()||name.to_lowercase().contains(&q.to_lowercase()))&&(self.tag.trim().is_empty()||tags.iter().any(|t|t.eq_ignore_ascii_case(self.tag.trim())))}
 pub fn filtered<'a>(&self,entries:&'a[HierarchyEntry])->Vec<&'a HierarchyEntry>{entries.iter().filter(|e|self.matches(&e.name,&e.tags)).collect()}
 pub fn tag_suggestions<'a>(&self,entries:&'a[HierarchyEntry])->Vec<&'a str>{let mut tags:Vec<&str>=entries.iter().flat_map(|e|e.tags.iter().map(String::as_str)).filter(|tag|tag.to_lowercase().contains(&self.tag.to_lowercase())).collect();tags.sort_unstable_by_key(|s|s.to_lowercase());tags.dedup_by(|a,b|a.eq_ignore_ascii_case(b));tags}
 pub fn ui(&mut self,ui:&mut egui::Ui){ui.horizontal(|ui|{ui.label("Search");ui.text_edit_singleline(&mut self.query);});ui.horizontal(|ui|{ui.label("Tag");ui.text_edit_singleline(&mut self.tag);});}
}
#[cfg(test)]mod tests{use super::*;#[test]fn filter_combines_name_and_tag(){let f=HierarchyFilter{query:"crate".into(),tag:"physics".into()};assert!(f.matches("Wood Crate",&["physics".into()]));assert!(!f.matches("Wood Crate",&["static".into()]));}
#[test]fn filtered_entries_preserve_source_order_and_identity(){let entries=vec![HierarchyEntry::new(4,"Wood Crate",["physics","destructible"]),HierarchyEntry::new(8,"Glass Bottle",["physics","liquid"]),HierarchyEntry::new(9,"Stone Wall",["static"])];let f=HierarchyFilter{query:"o".into(),tag:"physics".into()};let found=f.filtered(&entries);assert_eq!(found.iter().map(|e|e.entity_index).collect::<Vec<_>>(),vec![4,8]);}
#[test]fn suggestions_are_unique_case_insensitive_and_searchable(){let entries=vec![HierarchyEntry::new(0,"a",["Physics","physics","liquid"]),HierarchyEntry::new(1,"b",["static"])];let f=HierarchyFilter{tag:"phys".into(),..Default::default()};assert_eq!(f.tag_suggestions(&entries),vec!["Physics"]);}}
