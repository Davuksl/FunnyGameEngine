//! Network interest management / PVS (Potentially Visible Set)
//! Reduces bandwidth by only sending entities relevant to each client

use std::collections::{HashMap, HashSet};
use cgmath::{Vector3, MetricSpace, InnerSpace, Zero};
use crate::network::{EntityState, config::*};
use crate::types::EntityCategory;

/// Interest management for network entities
pub struct InterestManager {
    /// Client interest regions (client_id -> interest region)
    client_regions: HashMap<u32, InterestRegion>,
    /// Entity positions for culling (entity_id -> position)
    entity_positions: HashMap<u32, Vector3<f32>>,
    /// Grid-based spatial partition for fast queries
    spatial_grid: SpatialGrid,
    /// Interest radius per client
    default_interest_radius: f32,
}

/// Spatial grid for fast entity lookup
#[derive(Debug, Clone)]
pub struct SpatialGrid {
    cell_size: f32,
    cells: HashMap<(i32, i32, i32), HashSet<u32>>,
    world_bounds: (Vector3<f32>, Vector3<f32>),
}

impl SpatialGrid {
    pub fn new(cell_size: f32, bounds: (Vector3<f32>, Vector3<f32>)) -> Self {
        Self {
            cell_size,
            cells: HashMap::new(),
            world_bounds: bounds,
        }
    }

    fn world_to_cell(&self, pos: Vector3<f32>) -> (i32, i32, i32) {
        let x = (pos.x / self.cell_size).floor() as i32;
        let y = (pos.y / self.cell_size).floor() as i32;
        let z = (pos.z / self.cell_size).floor() as i32;
        (x, y, z)
    }

    pub fn insert(&mut self, entity_id: u32, position: Vector3<f32>) {
        let cell = self.world_to_cell(position);
        self.cells.entry(cell).or_default().insert(entity_id);
    }

    pub fn remove(&mut self, entity_id: u32, position: Vector3<f32>) {
        let cell = self.world_to_cell(position);
        if let Some(entities) = self.cells.get_mut(&cell) {
            entities.remove(&entity_id);
            if entities.is_empty() {
                self.cells.remove(&cell);
            }
        }
    }

    pub fn update(&mut self, entity_id: u32, old_pos: Vector3<f32>, new_pos: Vector3<f32>) {
        let old_cell = self.world_to_cell(old_pos);
        let new_cell = self.world_to_cell(new_pos);
        
        if old_cell != new_cell {
            if let Some(entities) = self.cells.get_mut(&old_cell) {
                entities.remove(&entity_id);
                if entities.is_empty() {
                    self.cells.remove(&old_cell);
                }
            }
            self.cells.entry(new_cell).or_default().insert(entity_id);
        }
    }

    pub fn query_radius(&self, center: Vector3<f32>, radius: f32, entity_positions: &HashMap<u32, Vector3<f32>>) -> HashSet<u32> {
        let mut result = HashSet::new();
        let cell_radius = (radius / self.cell_size).ceil() as i32;
        let center_cell = self.world_to_cell(center);
        
        for dx in -cell_radius..=cell_radius {
            for dy in -cell_radius..=cell_radius {
                for dz in -cell_radius..=cell_radius {
                    let cell = (center_cell.0 + dx, center_cell.1 + dy, center_cell.2 + dz);
                    if let Some(entities) = self.cells.get(&cell) {
                        for &entity_id in entities {
                            if let Some(&pos) = entity_positions.get(&entity_id) {
                                if (pos - center).magnitude2() <= radius * radius {
                                    result.insert(entity_id);
                                }
                            }
                        }
                    }
                }
            }
        }
        result
    }
}

/// Client interest region
#[derive(Debug, Clone)]
pub struct InterestRegion {
    pub center: Vector3<f32>,
    pub radius: f32,
    pub priority_layers: Vec<EntityCategory>,
    pub max_entities: usize,
}

impl InterestManager {
    pub fn new(interest_radius: f32) -> Self {
        Self {
            client_regions: HashMap::new(),
            entity_positions: HashMap::new(),
            spatial_grid: SpatialGrid::new(50.0, (
                Vector3::new(-1000.0, -1000.0, -1000.0),
                Vector3::new(1000.0, 1000.0, 1000.0),
            )),
            default_interest_radius: interest_radius,
        }
    }

    pub fn register_client(&mut self, client_id: u32, position: Vector3<f32>) {
        self.client_regions.insert(client_id, InterestRegion {
            center: position,
            radius: self.default_interest_radius,
            priority_layers: vec![
                EntityCategory::NetworkRemotePlayer,
                EntityCategory::DestructibleCrate,
                EntityCategory::WaterBottle,
                EntityCategory::RagdollBone,
                EntityCategory::Standard,
                EntityCategory::Structure,
            ],
            max_entities: 256,
        });
    }

    pub fn update_client_position(&mut self, client_id: u32, position: Vector3<f32>) {
        if let Some(region) = self.client_regions.get_mut(&client_id) {
            region.center = position;
        }
    }

    pub fn register_entity(&mut self, entity_id: u32, position: Vector3<f32>) {
        self.entity_positions.insert(entity_id, position);
        self.spatial_grid.insert(entity_id, position);
    }

    pub fn update_entity(&mut self, entity_id: u32, new_position: Vector3<f32>) {
        if let Some(&old_pos) = self.entity_positions.get(&entity_id) {
            self.spatial_grid.update(entity_id, old_pos, new_position);
            self.entity_positions.insert(entity_id, new_position);
        } else {
            self.register_entity(entity_id, new_position);
        }
    }

    pub fn remove_entity(&mut self, entity_id: u32) {
        if let Some(&pos) = self.entity_positions.get(&entity_id) {
            self.spatial_grid.remove(entity_id, pos);
            self.entity_positions.remove(&entity_id);
        }
    }

    /// Get entities that should be replicated to a client
    pub fn get_relevant_entities(&self, client_id: u32) -> Vec<u32> {
        let Some(region) = self.client_regions.get(&client_id) else {
            return Vec::new();
        };

        // Query spatial grid for nearby entities
        let candidates = self.spatial_grid.query_radius(region.center, region.radius, &self.entity_positions);
        
        // Filter by priority layers and max entities
        let mut result: Vec<_> = candidates.into_iter()
            .filter(|id| {
                // Could add priority filtering here
                true
            })
            .take(region.max_entities)
            .collect();
        
        // Sort by distance (closest first)
        result.sort_by(|a, b| {
            let pos_a = self.entity_positions.get(a).copied().unwrap_or(Vector3::zero());
            let pos_b = self.entity_positions.get(b).copied().unwrap_or(Vector3::zero());
            let dist_a = (pos_a - region.center).magnitude2();
            let dist_b = (pos_b - region.center).magnitude2();
            dist_a.partial_cmp(&dist_b).unwrap()
        });

        result
    }

    pub fn set_interest_radius(&mut self, client_id: u32, radius: f32) {
        if let Some(region) = self.client_regions.get_mut(&client_id) {
            region.radius = radius;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cgmath::Vector3;
    use std::collections::HashMap;

    #[test]
    fn test_spatial_grid() {
        let mut grid = SpatialGrid::new(10.0, (
            Vector3::new(-100.0, -100.0, -100.0),
            Vector3::new(100.0, 100.0, 100.0),
        ));
        
        let mut positions = HashMap::new();
        grid.insert(1, Vector3::new(5.0, 5.0, 5.0));
        positions.insert(1, Vector3::new(5.0, 5.0, 5.0));
        grid.insert(2, Vector3::new(15.0, 5.0, 5.0));
        positions.insert(2, Vector3::new(15.0, 5.0, 5.0));
        grid.insert(3, Vector3::new(50.0, 50.0, 50.0));
        positions.insert(3, Vector3::new(50.0, 50.0, 50.0));
        
        let nearby = grid.query_radius(Vector3::new(0.0, 0.0, 0.0), 20.0, &positions);
        assert!(nearby.contains(&1));
        assert!(nearby.contains(&2));
        assert!(!nearby.contains(&3));
    }

    #[test]
    fn test_interest_manager() {
        let mut manager = InterestManager::new(50.0);
        manager.register_client(1, Vector3::new(0.0, 0.0, 0.0));
        
        manager.register_entity(10, Vector3::new(10.0, 0.0, 0.0));
        manager.register_entity(20, Vector3::new(60.0, 0.0, 0.0));
        manager.register_entity(30, Vector3::new(100.0, 0.0, 0.0));
        
        let relevant = manager.get_relevant_entities(1);
        assert!(relevant.contains(&10));
        assert!(!relevant.contains(&20)); // Beyond 50 radius
        assert!(!relevant.contains(&30));
    }
}