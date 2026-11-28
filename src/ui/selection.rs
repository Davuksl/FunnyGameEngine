use std::collections::BTreeSet;

/// Selection state is keyed by stable editor IDs rather than row positions, so
/// filtering or sorting the hierarchy does not silently select another object.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EntitySelection {
    selected: BTreeSet<u64>,
    anchor: Option<u64>,
}

impl EntitySelection {
    pub fn selected_ids(&self) -> impl Iterator<Item = u64> + '_ { self.selected.iter().copied() }
    pub fn contains(&self, id: u64) -> bool { self.selected.contains(&id) }
    pub fn is_empty(&self) -> bool { self.selected.is_empty() }
    pub fn clear(&mut self) { self.selected.clear(); self.anchor = None; }
    pub fn select_only(&mut self, id: u64) { self.selected.clear(); self.selected.insert(id); self.anchor = Some(id); }
    pub fn toggle(&mut self, id: u64) { if !self.selected.remove(&id) { self.selected.insert(id); self.anchor = Some(id); } else if self.anchor == Some(id) { self.anchor = self.selected.iter().next().copied(); } }
    /// Select a visible range between the anchor and `id`; if the anchor is no
    /// longer visible, this behaves like selecting only `id`.
    pub fn select_range(&mut self, visible_ids: &[u64], id: u64) {
        let Some(index) = visible_ids.iter().position(|candidate| *candidate == id) else { return; };
        let Some(anchor_index) = self.anchor.and_then(|anchor| visible_ids.iter().position(|candidate| *candidate == anchor)) else { self.select_only(id); return; };
        let (start, end) = if anchor_index <= index { (anchor_index, index) } else { (index, anchor_index) };
        self.selected.clear();
        self.selected.extend(visible_ids[start..=end].iter().copied());
    }
    pub fn retain_existing(&mut self, existing_ids: &BTreeSet<u64>) { self.selected.retain(|id| existing_ids.contains(id)); if self.anchor.is_some_and(|id| !existing_ids.contains(&id)) { self.anchor = self.selected.iter().next().copied(); } }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn range_selection_tracks_visible_order() { let mut s=EntitySelection::default();s.select_only(20);s.select_range(&[9,20,8,11],11);assert_eq!(s.selected_ids().collect::<Vec<_>>(),vec![8,11,20]); }
    #[test] fn pruning_removes_deleted_ids_and_repairs_anchor() { let mut s=EntitySelection::default();s.select_only(3);s.toggle(7);s.retain_existing(&[7].into_iter().collect());assert_eq!(s.selected_ids().collect::<Vec<_>>(),vec![7]);s.select_range(&[1,7,2],2);assert_eq!(s.selected_ids().collect::<Vec<_>>(),vec![2,7]); }
    #[test] fn unknown_range_target_does_not_change_selection() { let mut s=EntitySelection::default();s.select_only(1);s.select_range(&[1,2],8);assert!(s.contains(1));assert!(!s.contains(8)); }
}
