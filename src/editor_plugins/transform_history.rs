use crate::types::TransformData;

#[derive(Debug, Clone, PartialEq)]
struct TransformCommand { entity_id:u64, before:TransformData, after:TransformData }

/// Bounded undo/redo history for editor transform changes.
#[derive(Debug, Clone)]
pub struct TransformHistory { commands:Vec<TransformCommand>, cursor:usize, capacity:usize }

impl Default for TransformHistory { fn default()->Self{Self::new(128)} }
impl TransformHistory {
 pub fn new(capacity:usize)->Self{Self{commands:Vec::new(),cursor:0,capacity:capacity.max(1)}}
 pub fn can_undo(&self)->bool{self.cursor>0}
 pub fn can_redo(&self)->bool{self.cursor<self.commands.len()}
 pub fn record(&mut self,entity_id:u64,before:TransformData,after:TransformData){if before==after{return}self.commands.truncate(self.cursor);self.commands.push(TransformCommand{entity_id,before,after});self.cursor=self.commands.len();if self.commands.len()>self.capacity{let overflow=self.commands.len()-self.capacity;self.commands.drain(0..overflow);self.cursor-=overflow;}}
 pub fn undo(&mut self)->Option<(u64,TransformData)>{if !self.can_undo(){return None}self.cursor-=1;let c=&self.commands[self.cursor];Some((c.entity_id,c.before.clone()))}
 pub fn redo(&mut self)->Option<(u64,TransformData)>{if !self.can_redo(){return None}let c=&self.commands[self.cursor];self.cursor+=1;Some((c.entity_id,c.after.clone()))}
 pub fn clear(&mut self){self.commands.clear();self.cursor=0;}
}

#[cfg(test)]mod tests{use super::*;use cgmath::Vector3;fn moved(x:f32)->TransformData{TransformData{position:Vector3::new(x,0.0,0.0),..Default::default()}}
#[test]fn undo_redo_returns_entity_and_snapshot(){let mut h=TransformHistory::default();h.record(42,moved(0.0),moved(3.0));assert_eq!(h.undo(),Some((42,moved(0.0))));assert_eq!(h.redo(),Some((42,moved(3.0))));}
#[test]fn new_edit_discards_redo_branch(){let mut h=TransformHistory::default();h.record(1,moved(0.0),moved(1.0));h.undo();h.record(1,moved(0.0),moved(2.0));assert!(!h.can_redo());assert_eq!(h.undo(),Some((1,moved(0.0))));}
#[test]fn history_is_bounded_and_ignores_noop_edits(){let mut h=TransformHistory::new(2);h.record(1,moved(0.0),moved(0.0));h.record(1,moved(0.0),moved(1.0));h.record(1,moved(1.0),moved(2.0));h.record(1,moved(2.0),moved(3.0));assert_eq!(h.undo(),Some((1,moved(2.0))));assert_eq!(h.undo(),Some((1,moved(1.0))));assert_eq!(h.undo(),None);}}
