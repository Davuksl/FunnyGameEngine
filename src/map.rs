use cgmath::*;
use crate::model::{Entity, EntityType};
use crate::physics::{JointConstraint, Ragdoll, RigidBody, RubikonPhysicsWorld};

pub fn build_gm_construct_playground(
    entities: &mut Vec<Entity>,
    physics: &mut RubikonPhysicsWorld,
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

    // Water Surface Plane (uses animated wave shader)
    entities.push(Entity::new_with_type(
        "Water_Surface_Plane",
        Vector3::new(10.0, 0.35, 10.0),
        Vector3::new(4.8, 0.05, 4.8),
        [0.1, 0.55, 0.95, 0.65], // Semi-transparent animated water
        EntityType::WaterPlane,
    ));

    // Giant Water Dispenser Bottle (Can be shot to leak water!)
    entities.push(Entity::new_with_type(
        "Giant_Water_Cooler_Bottle",
        Vector3::new(10.0, 2.5, 10.0),
        Vector3::new(1.2, 2.2, 1.2),
        [0.2, 0.75, 1.0, 0.8], // Glass blue bottle
        EntityType::WaterBottle,
    ));

    // Several hand-held Water Bottles on the ground
    for i in 0..3 {
        entities.push(Entity::new_with_type(
            &format!("Small_Water_Bottle_{}", i + 1),
            Vector3::new(8.0 + (i as f32) * 1.5, 1.0, 6.0),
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
    physics: &mut RubikonPhysicsWorld,
) {
    physics.bodies.clear();
    physics.ragdolls.clear();

    let mut ragdoll_bones: Vec<(String, usize)> = Vec::new();

    for (e_idx, entity) in entities.iter_mut().enumerate() {
        match entity.entity_type {
            EntityType::DestructibleCrate => {
                let mut b = RigidBody::new_box(
                    entity.position,
                    entity.scale,
                    2.0,
                    Some(e_idx),
                );
                b.is_destructible = true;
                let b_idx = physics.bodies.len();
                physics.bodies.push(b);
                entity.physics_body_index = Some(b_idx);
            }
            EntityType::WaterBottle => {
                let mut b = RigidBody::new_box(
                    entity.position,
                    entity.scale,
                    1.5,
                    Some(e_idx),
                );
                b.is_water_bottle = true;
                let b_idx = physics.bodies.len();
                physics.bodies.push(b);
                entity.physics_body_index = Some(b_idx);
            }
            EntityType::RagdollBone => {
                let b = RigidBody::new_box(
                    entity.position,
                    entity.scale,
                    1.2,
                    Some(e_idx),
                );
                let b_idx = physics.bodies.len();
                ragdoll_bones.push((entity.name.clone(), b_idx));
                physics.bodies.push(b);
                entity.physics_body_index = Some(b_idx);
            }
            EntityType::Standard => {
                let b = RigidBody::new_box(
                    entity.position,
                    entity.scale,
                    2.5,
                    Some(e_idx),
                );
                let b_idx = physics.bodies.len();
                physics.bodies.push(b);
                entity.physics_body_index = Some(b_idx);
            }
            EntityType::Structure | EntityType::WaterPlane => {
                entity.physics_body_index = None;
            }
        }
    }

    // Connect Ragdoll Bone joints (Head - Torso - Arms - Legs)
    // Finding bones by suffix...
    // Hey audio dev: When this dummy slams into the floor at > 15 m/s, please play a bone-crunch sound
    // or an old-school Source engine Wilhelm scream.
    let mut head = None;
    let mut torso = None;
    let mut larm = None;
    let mut rarm = None;
    let mut legs = None;

    for (name, b_idx) in ragdoll_bones {
        if name.ends_with("_Head") { head = Some(b_idx); }
        if name.ends_with("_Torso") { torso = Some(b_idx); }
        if name.ends_with("_LeftArm") { larm = Some(b_idx); }
        if name.ends_with("_RightArm") { rarm = Some(b_idx); }
        if name.ends_with("_Legs") { legs = Some(b_idx); }
    }

    if let (Some(h), Some(t), Some(la), Some(ra), Some(lg)) = (head, torso, larm, rarm, legs) {
        let joints = vec![
            JointConstraint { body_a: h, body_b: t, target_dist: 0.8, stiffness: 0.8 },
            JointConstraint { body_a: t, body_b: la, target_dist: 0.75, stiffness: 0.7 },
            JointConstraint { body_a: t, body_b: ra, target_dist: 0.75, stiffness: 0.7 },
            JointConstraint { body_a: t, body_b: lg, target_dist: 1.1, stiffness: 0.8 },
        ];

        physics.ragdolls.push(Ragdoll {
            name: "Default_Ragdoll".to_string(),
            body_indices: vec![h, t, la, ra, lg],
            joints,
        });
    }
}
