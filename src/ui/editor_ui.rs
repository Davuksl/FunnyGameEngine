use crate::types::EditorPlugin;
#[derive(Debug,Clone,Default,PartialEq,Eq)] pub struct EditorUiPlugin { pub active:bool }
impl EditorPlugin for EditorUiPlugin { fn plugin_name(&self)->&'static str{"Editor UI Tools"} fn is_active(&self)->bool{self.active} }
#[cfg(test)]mod tests{use super::*;use crate::types::EditorPlugin;#[test]fn plugin_binding_reports_name_and_activation(){let mut p=EditorUiPlugin::default();assert!(!p.is_active());p.active=true;assert_eq!(p.plugin_name(),"Editor UI Tools");assert!(p.is_active());}}
