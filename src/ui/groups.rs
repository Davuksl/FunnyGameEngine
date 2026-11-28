use std::collections::{BTreeMap,BTreeSet};

#[derive(Debug,Clone,Default,PartialEq,Eq)]pub struct EntityGroups{entity_group:BTreeMap<u64,String>,groups:BTreeMap<String,BTreeSet<u64>>}
impl EntityGroups{
 pub fn assign(&mut self,entity_id:u64,group:&str)->bool{let name=group.trim();if name.is_empty(){return false}let normalized=name.to_lowercase();self.unassign(entity_id);self.entity_group.insert(entity_id,normalized.clone());self.groups.entry(normalized).or_default().insert(entity_id);true}
 pub fn unassign(&mut self,entity_id:u64)->bool{let Some(group)=self.entity_group.remove(&entity_id)else{return false};if let Some(members)=self.groups.get_mut(&group){members.remove(&entity_id);if members.is_empty(){self.groups.remove(&group);}}true}
 pub fn group_of(&self,entity_id:u64)->Option<&str>{self.entity_group.get(&entity_id).map(String::as_str)}
 pub fn members(&self,group:&str)->impl Iterator<Item=u64>+'_ {self.groups.get(&group.trim().to_lowercase()).into_iter().flat_map(|members|members.iter().copied())}
 pub fn group_names(&self)->impl Iterator<Item=&str>{self.groups.keys().map(String::as_str)}
 pub fn retain_existing(&mut self,ids:&BTreeSet<u64>){let removed:Vec<_>=self.entity_group.keys().filter(|id|!ids.contains(id)).copied().collect();for id in removed{self.unassign(id);}}
}
#[cfg(test)]mod tests{use super::*;#[test]fn reassignment_and_queries_are_normalized(){let mut groups=EntityGroups::default();assert!(groups.assign(1," Props "));groups.assign(2,"props");assert_eq!(groups.members("PROPS").collect::<Vec<_>>(),vec![1,2]);groups.assign(1,"Lighting");assert_eq!(groups.group_of(1),Some("lighting"));assert_eq!(groups.members("props").collect::<Vec<_>>(),vec![2]);}
#[test]fn empty_groups_are_removed_and_deleted_entities_pruned(){let mut groups=EntityGroups::default();groups.assign(1,"test");groups.assign(2,"test");groups.retain_existing(&[2].into_iter().collect());assert_eq!(groups.members("test").collect::<Vec<_>>(),vec![2]);groups.unassign(2);assert_eq!(groups.group_names().count(),0);assert!(!groups.assign(3," "));}}
