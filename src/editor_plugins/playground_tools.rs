use crate::types::EditorPlugin;
#[derive(Debug,Clone,Default,PartialEq,Eq)] pub struct PlaygroundToolsPlugin { pub active:bool }
impl EditorPlugin for PlaygroundToolsPlugin { fn plugin_name(&self)->&'static str{"Playground Tools"} fn is_active(&self)->bool{self.active} }
