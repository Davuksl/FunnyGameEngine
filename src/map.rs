use cgmath::*;
use crate::model::{Entity, EntityType};
use crate::physics::{FunnyPhysicsWorld, JointConstraint, Ragdoll, RigidBody, StaticBox};
use std::collections::HashMap;

/// Inside of the raised water tub (x/z centre, inner half size, floor height, rim height).
pub const POOL_CENTER: [f32; 2] = [10.0, 10.0];
pub const POOL_INNER_HALF: f32 = 4.6;
pub const POOL_FLOOR_Y: f32 = 0.4;
pub const POOL_RIM_TOP_Y: f32 = 1.6;

/// True if a point is inside the tub, below the rim.
pub fn point_in_pool(p: Vector3<f32>) -> bool {
    (p.x - POOL_CENTER[0]).abs() < POOL_INNER_HALF
        && (p.z - POOL_CENTER[1]).abs() < POOL_INNER_HALF
        && p.y < POOL_RIM_TOP_Y
}

pub fn build_gm_construct_playground(
    entities: &mut Vec<Entity>,
    physics: &mut FunnyPhysicsWorld,
) {
    entities.clear();
    physics.bodies.clear();
    physics.ragdolls.clear();

    // 1. Cozy GM Construct Main Courtyard Grass & Concrete Plaza
    // Friendly, bright, not scary or intimidating!
    // Main Plaza Floor
    entities.push(Entity::new_with_type(
        "Construct_Plaza_Grass",
        Vector3::new(0.0, -0.2, 0.0),
        Vector3::new(28.0, 0.2, 28.0),
        [0.32, 0.55, 0.28, 1.0], // Pleasant GMod grass green
        EntityType::Structure,
    ));

    // Raised concrete test platform
    entities.push(Entity::new_with_type(
        "Concrete_Test_Pad",
        Vector3::new(0.0, 0.1, 0.0),
        Vector3::new(8.0, 0.1, 8.0),
        [0.72, 0.74, 0.75, 1.0], // Clean concrete
        EntityType::Structure,
    ));

    // Cozy White Building (Iconic GM Construct building, cute & friendly scale)
    entities.push(Entity::new_with_type(
        "Construct_White_Building",
        Vector3::new(-16.0, 4.0, 0.0),
        Vector3::new(4.0, 4.0, 10.0),
        [0.88, 0.90, 0.92, 1.0],
        EntityType::Structure,
    ));

    // Cozy Brick Tower
    entities.push(Entity::new_with_type(
        "Construct_Brick_Pillar",
        Vector3::new(16.0, 5.0, 0.0),
        Vector3::new(3.0, 5.0, 3.0),
        [0.78, 0.45, 0.38, 1.0], // Warm brick orange
        EntityType::Structure,
    ));

    // Playground ramps
    entities.push(Entity::new_with_type(
        "Playground_Ramp",
        Vector3::new(0.0, 0.6, -14.0),
        Vector3::new(6.0, 0.6, 3.0),
        [0.85, 0.85, 0.82, 1.0],
        EntityType::Structure,
    ));

    // 2. Liquid Physics Test: Cozy Water Pool with Animated Liquid Shader
    // Water basin border
    entities.push(Entity::new_with_type(
        "Water_Pool_Basin",
        Vector3::new(10.0, 0.2, 10.0),
        Vector3::new(5.0, 0.2, 5.0),
        [0.4, 0.42, 0.45, 1.0],
        EntityType::Structure,
    ));

    // Tub rim: four walls so the pool is something you have to lob things into.
    let rim_half_h = (POOL_RIM_TOP_Y - POOL_FLOOR_Y) / 2.0;
    let rim_y = POOL_FLOOR_Y + rim_half_h;
    let (cx, cz, r) = (POOL_CENTER[0], POOL_CENTER[1], POOL_INNER_HALF);
    let rims = [
        ("Water_Pool_Rim_North", Vector3::new(cx, rim_y, cz - r - 0.2), Vector3::new(r + 0.4, rim_half_h, 0.2)),
        ("Water_Pool_Rim_South", Vector3::new(cx, rim_y, cz + r + 0.2), Vector3::new(r + 0.4, rim_half_h, 0.2)),
        ("Water_Pool_Rim_West", Vector3::new(cx - r - 0.2, rim_y, cz), Vector3::new(0.2, rim_half_h, r)),
        ("Water_Pool_Rim_East", Vector3::new(cx + r + 0.2, rim_y, cz), Vector3::new(0.2, rim_half_h, r)),
    ];
    for (name, pos, half) in rims {
        entities.push(Entity::new_with_type(name, pos, half, [0.55, 0.57, 0.6, 1.0], EntityType::Structure));
    }

    // Stairs up the side of the white building, so the roof is reachable on foot.
    // Each step rises 0.4m - just under the player's step-up height.
    for k in 0..20 {
        let top = (k + 1) as f32 * 0.4;
        entities.push(Entity::new_with_type(
            &format!("Building_Stair_{:02}", k + 1),
            Vector3::new(-10.9, top / 2.0, -9.7 + k as f32 * 0.6),
            Vector3::new(1.1, top / 2.0, 0.3),
            [0.80, 0.80, 0.78, 1.0],
            EntityType::Structure,
        ));
    }

    // Water Surface Plane (uses animated wave shader). Not solid: things sink into it.
    entities.push(Entity::new_with_type(
        "Water_Surface_Plane",
        Vector3::new(cx, POOL_RIM_TOP_Y - 0.45, cz),
        Vector3::new(r, 0.05, r),
        [0.1, 0.55, 0.95, 0.65], // Semi-transparent animated water
        EntityType::WaterPlane,
    ));

    // Giant Water Dispenser Bottle (Can be shot to leak water!)
    entities.push(Entity::new_with_type(
        "Giant_Water_Cooler_Bottle",
        Vector3::new(21.0, 2.2, 10.0),
        Vector3::new(1.2, 2.2, 1.2),
        [0.2, 0.75, 1.0, 0.8], // Glass blue bottle
        EntityType::WaterBottle,
    ));

    // Several hand-held Water Bottles on the ground
    for i in 0..3 {
        entities.push(Entity::new_with_type(
            &format!("Small_Water_Bottle_{}", i + 1),
            Vector3::new(8.0 + (i as f32) * 1.5, 0.7, 3.0),
            Vector3::new(0.3, 0.7, 0.3),
            [0.25, 0.8, 0.95, 0.82],
            EntityType::WaterBottle,
        ));
    }

    // 3. Destructible Crates (Stackable physics boxes)
    let crate_positions = [
        Vector3::new(-2.0, 1.0, 2.0),
        Vector3::new(-2.0, 2.2, 2.0),
        Vector3::new(-0.8, 1.0, 2.0),
        Vector3::new(-1.4, 3.4, 2.0),
        Vector3::new(2.0, 1.0, -2.0),
        Vector3::new(3.2, 1.0, -2.0),
        Vector3::new(2.6, 2.2, -2.0),
    ];

    for (i, pos) in crate_positions.iter().enumerate() {
        entities.push(Entity::new_with_type(
            &format!("Destructible_Crate_{}", i + 1),
            *pos,
            Vector3::new(0.55, 0.55, 0.55),
            [0.72, 0.52, 0.35, 1.0], // Wood tone
            EntityType::DestructibleCrate,
        ));
    }

    // 4. Default Interactive Ragdoll Test Dummy
    let doll_base = Vector3::new(0.0, 2.5, -4.0);
    let doll_name = "Ragdoll_Dummy";

    let head_ent = Entity::new_with_type(
        &format!("{}_Head", doll_name),
        doll_base + Vector3::new(0.0, 1.2, 0.0),
        Vector3::new(0.35, 0.35, 0.35),
        [0.98, 0.85, 0.75, 1.0],
        EntityType::RagdollBone,
    );
    let torso_ent = Entity::new_with_type(
        &format!("{}_Torso", doll_name),
        doll_base + Vector3::new(0.0, 0.5, 0.0),
        Vector3::new(0.5, 0.7, 0.3),
        [0.25, 0.45, 0.9, 1.0], // Classic Blue shirt
        EntityType::RagdollBone,
    );
    let larm_ent = Entity::new_with_type(
        &format!("{}_LeftArm", doll_name),
        doll_base + Vector3::new(-0.75, 0.5, 0.0),
        Vector3::new(0.2, 0.55, 0.2),
        [0.95, 0.8, 0.7, 1.0],
        EntityType::RagdollBone,
    );
    let rarm_ent = Entity::new_with_type(
        &format!("{}_RightArm", doll_name),
        doll_base + Vector3::new(0.75, 0.5, 0.0),
        Vector3::new(0.2, 0.55, 0.2),
        [0.95, 0.8, 0.7, 1.0],
        EntityType::RagdollBone,
    );
    let legs_ent = Entity::new_with_type(
        &format!("{}_Legs", doll_name),
        doll_base + Vector3::new(0.0, -0.6, 0.0),
        Vector3::new(0.45, 0.75, 0.25),
        [0.2, 0.2, 0.25, 1.0], // Dark Jeans
        EntityType::RagdollBone,
    );

    entities.push(head_ent);
    entities.push(torso_ent);
    entities.push(larm_ent);
    entities.push(rarm_ent);
    entities.push(legs_ent);

    // Build physics bodies for all dynamic items
    rebuild_physics_from_entities(entities, physics);
}

pub fn rebuild_physics_from_entities(
    entities: &mut [Entity],
    physics: &mut FunnyPhysicsWorld,
) {
    // Keep the simulation state of bodies whose entity still exists, so spawning
    // or deleting one prop doesn't reset everyone else's velocity/health/water.
    let mut previous: HashMap<u64, RigidBody> = physics
        .bodies
        .drain(..)
        .filter_map(|b| b.entity_id.map(|id| (id, b)))
        .collect();
    physics.ragdolls.clear();
    physics.static_colliders.clear();

    let mut ragdoll_bones: Vec<(String, usize)> = Vec::new();

    for (e_idx, entity) in entities.iter_mut().enumerate() {
        let mut body = match entity.entity_type {
            EntityType::DestructibleCrate => {
                let mut b = RigidBody::new_box(entity.position, entity.scale, 2.0, Some(e_idx));
                b.is_destructible = true;
                b
            }
            EntityType::WaterBottle => {
                let mut b = RigidBody::new_box(entity.position, entity.scale, 1.5, Some(e_idx));
                b.is_water_bottle = true;
                b
            }
            EntityType::RagdollBone => RigidBody::new_box(entity.position, entity.scale, 1.2, Some(e_idx)),
            EntityType::Standard => RigidBody::new_box(entity.position, entity.scale, 2.5, Some(e_idx)),
            EntityType::Structure => {
                physics.static_colliders.push(StaticBox::new(entity.position, entity.scale));
                entity.physics_body_index = None;
                continue;
            }
            EntityType::WaterPlane => {
                entity.physics_body_index = None;
                continue;
            }
        };

        if let Some(old) = previous.remove(&entity.id) {
            body.velocity = old.velocity;
            body.angular_velocity = old.angular_velocity;
            body.rotation = old.rotation;
            body.health = old.health;
            body.liquid_level = old.liquid_level;
            body.is_leaking = old.is_leaking;
            body.is_sleeping = old.is_sleeping;
            body.sleep_timer = old.sleep_timer;
        } else {
            body.rotation = entity.rotation;
        }
        body.entity_id = Some(entity.id);

        let b_idx = physics.bodies.len();
        if entity.entity_type == EntityType::RagdollBone {
            ragdoll_bones.push((entity.name.clone(), b_idx));
        }
        physics.bodies.push(body);
        entity.physics_body_index = Some(b_idx);
    }

    // Connect Ragdoll Bone joints (Head - Torso - Arms - Legs)
    // Finding bones by suffix...
    // Hey audio dev: When this dummy slams into the floor at > 15 m/s, please play a bone-crunch sound
    // or an old-school Source engine Wilhelm scream.
    // Group bones by name prefix ("Ragdoll_3_Head" -> "Ragdoll_3") so every spawned
    // ragdoll gets its own skeleton instead of only the last one being jointed.
    let mut groups: Vec<(String, [Option<usize>; 5])> = Vec::new();
    const PARTS: [&str; 5] = ["_Head", "_Torso", "_LeftArm", "_RightArm", "_Legs"];
    for (name, b_idx) in ragdoll_bones {
        let Some((part, suffix)) = PARTS.iter().enumerate().find(|(_, s)| name.ends_with(*s)) else {
            continue;
        };
        let prefix = name[..name.len() - suffix.len()].to_string();
        let slot = match groups.iter().position(|(p, _)| *p == prefix) {
            Some(i) => i,
            None => {
                groups.push((prefix, [None; 5]));
                groups.len() - 1
            }
        };
        groups[slot].1[part] = Some(b_idx);
    }

    for (prefix, parts) in groups {
        if let [Some(h), Some(t), Some(la), Some(ra), Some(lg)] = parts {
            physics.ragdolls.push(Ragdoll {
                name: prefix,
                body_indices: vec![h, t, la, ra, lg],
                joints: vec![
                    JointConstraint::new(h, t, 0.8, 0.85),
                    JointConstraint::new(t, la, 0.75, 0.75),
                    JointConstraint::new(t, ra, 0.75, 0.75),
                    JointConstraint::new(t, lg, 1.1, 0.85),
                ],
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rebuild_keeps_state_of_surviving_bodies() {
        let mut entities = Vec::new();
        let mut physics = FunnyPhysicsWorld::new();
        build_gm_construct_playground(&mut entities, &mut physics);

        let crate_idx = entities.iter().position(|e| e.name == "Destructible_Crate_3").unwrap();
        let b = entities[crate_idx].physics_body_index.unwrap();
        physics.bodies[b].health = 42.0;
        physics.bodies[b].velocity = Vector3::new(1.0, 2.0, 3.0);

        // Delete an entity *before* it so every index shifts.
        let first_crate = entities.iter().position(|e| e.name == "Destructible_Crate_1").unwrap();
        entities.remove(first_crate);
        rebuild_physics_from_entities(&mut entities, &mut physics);

        let crate_idx = entities.iter().position(|e| e.name == "Destructible_Crate_3").unwrap();
        let b = entities[crate_idx].physics_body_index.unwrap();
        assert_eq!(physics.bodies[b].health, 42.0);
        assert_eq!(physics.bodies[b].velocity, Vector3::new(1.0, 2.0, 3.0));
        assert_eq!(physics.bodies[b].entity_index, Some(crate_idx));
    }

    #[test]
    fn structures_become_static_colliders() {
        let mut entities = Vec::new();
        let mut physics = FunnyPhysicsWorld::new();
        build_gm_construct_playground(&mut entities, &mut physics);
        let structures = entities.iter().filter(|e| e.entity_type == EntityType::Structure).count();
        assert_eq!(physics.static_colliders.len(), structures);
    }

    #[test]
    fn two_ragdolls_get_two_skeletons() {
        let mut entities = Vec::new();
        for doll in ["A", "B"] {
            for part in ["_Head", "_Torso", "_LeftArm", "_RightArm", "_Legs"] {
                entities.push(Entity::new_with_type(
                    &format!("{doll}{part}"),
                    Vector3::new(0.0, 2.0, 0.0),
                    Vector3::new(0.3, 0.3, 0.3),
                    [1.0; 4],
                    EntityType::RagdollBone,
                ));
            }
        }
        let mut physics = FunnyPhysicsWorld::new();
        rebuild_physics_from_entities(&mut entities, &mut physics);
        assert_eq!(physics.ragdolls.len(), 2);
    }

    #[test]
    fn pool_point_test() {
        assert!(point_in_pool(Vector3::new(POOL_CENTER[0], 1.0, POOL_CENTER[1])));
        assert!(!point_in_pool(Vector3::new(POOL_CENTER[0], 3.0, POOL_CENTER[1])));
        assert!(!point_in_pool(Vector3::new(0.0, 1.0, 0.0)));
    }
}
