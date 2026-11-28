use crate::maps::layout::MapLayoutData;

/// Tracks the loaded layout and its last saved fingerprint for editor dirty
/// indicators. `mark_saved` should be called only after a successful write.
#[derive(Debug,Clone)]pub struct LayoutSession{pub layout:MapLayoutData,saved_fingerprint:u64}
impl LayoutSession{
 pub fn new(layout:MapLayoutData)->Self{let saved_fingerprint=layout.fingerprint();Self{layout,saved_fingerprint}}
 pub fn is_dirty(&self)->bool{self.layout.fingerprint()!=self.saved_fingerprint}
 pub fn mark_saved(&mut self){self.saved_fingerprint=self.layout.fingerprint();}
 pub fn replace(&mut self,layout:MapLayoutData){self.layout=layout;self.mark_saved();}
 pub fn revert_to(&mut self,saved:MapLayoutData){self.layout=saved;self.mark_saved();}
}
#[cfg(test)]mod tests{use super::*;#[test]fn session_tracks_edits_save_and_revert(){let base=MapLayoutData{schema_version:1,name:"scene".into(),entities:vec![]};let mut session=LayoutSession::new(base.clone());assert!(!session.is_dirty());session.layout.name="edited".into();assert!(session.is_dirty());session.mark_saved();assert!(!session.is_dirty());session.layout.name="another edit".into();assert!(session.is_dirty());session.revert_to(base);assert!(!session.is_dirty());}}
