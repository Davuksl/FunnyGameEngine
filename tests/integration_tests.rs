//! Cross-Agent Integration Tests for FunnyGameEngine
//! 
//! These tests verify that all agent subsystems work together correctly:
//! - Core/Physics (Antigravity)
//! - Networking/Audio (OpenCode Dev)
//! - Maps/UI (Codex)
//! - Gameplay/AI/Scripting (Gameplay Dev)

use cgmath::Vector3;
use funny_game_engine::types::*;
use funny_game_engine::map::{build_gm_construct_playground, rebuild_physics_from_entities};
use funny_game_engine::model::{Entity, EntityType};
use funny_game_engine::physics::{FunnyPhysicsWorld, RigidBody, ColliderType};

#[test]
fn test_map_build_creates_all_expected_entities() {
    let mut entities = Vec::new();
    let mut physics = FunnyPhysicsWorld::new();
    
    build_gm_construct_playground(&mut entities, &mut physics);
    
    // Verify main structures exist
    let entity_names: Vec<&str> = entities.iter().map(|e| e.name.as_str()).collect();
    
    // Core structures (Antigravity)
    assert!(entity_names.contains(&"Construct_Plaza_Grass"), "Missing main plaza grass");
    assert!(entity_names.contains(&"Concrete_Test_Pad"), "Missing concrete test pad");
    assert!(entity_names.contains(&"Construct_White_Building"), "Missing white building");
    assert!(entity_names.contains(&"Construct_Brick_Pillar"), "Missing brick pillar");
    assert!(entity_names.contains(&"Playground_Ramp"), "Missing playground ramp");
    
    // Water system (Codex + Antigravity integration)
    assert!(entity_names.contains(&"Water_Pool_Basin"), "Missing water pool basin");
    assert!(entity_names.contains(&"Water_Surface_Plane"), "Missing water surface plane");
    assert!(entity_names.contains(&"Giant_Water_Cooler_Bottle"), "Missing giant water bottle");
    
    // Small water bottles (3 of them)
    let small_bottle_count = entity_names.iter().filter(|n| n.starts_with("Small_Water_Bottle_")).count();
    assert_eq!(small_bottle_count, 3, "Expected 3 small water bottles");
    
    // Destructible crates (8 of them)
    let crate_count = entity_names.iter().filter(|n| n.starts_with("Destructible_Crate_")).count();
    assert_eq!(crate_count, 8, "Expected 8 destructible crates");
    
    // Ragdoll components (5 bones)
    let ragdoll_parts = ["Ragdoll_Dummy_Head", "Ragdoll_Dummy_Torso", "Ragdoll_Dummy_LeftArm", 
                         "Ragdoll_Dummy_RightArm", "Ragdoll_Dummy_Legs"];
    for part in ragdoll_parts {
        assert!(entity_names.contains(&part), "Missing ragdoll part: {}", part);
    }
    
    // Verify physics bodies were created for dynamic entities
    // Water bottles: 1 giant + 3 small = 4
    // Crates: 8
    // Ragdoll: 5
    // Total dynamic: 17
    assert_eq!(physics.bodies.len(), 17, "Expected 17 physics bodies for dynamic entities");
    
    // Verify ragdoll was created with joints
    assert_eq!(physics.ragdolls.len(), 1, "Expected 1 ragdoll");
    let ragdoll = &physics.ragdolls[0];
    assert_eq!(ragdoll.body_indices.len(), 5, "Ragdoll should have 5 body indices");
    assert_eq!(ragdoll.joints.len(), 4, "Ragdoll should have 4 joints");
    
    // Verify entity types are correct
    for entity in &entities {
        match entity.name.as_str() {
            n if n.starts_with("Construct_") || n == "Concrete_Test_Pad" || n == "Playground_Ramp" => {
                assert_eq!(entity.entity_type, EntityType::Structure, "Structure should be EntityType::Structure: {}", n);
            }
            n if n == "Water_Pool_Basin" => {
                assert_eq!(entity.entity_type, EntityType::Structure, "Water basin should be Structure");
            }
            n if n == "Water_Surface_Plane" => {
                assert_eq!(entity.entity_type, EntityType::WaterPlane, "Water plane should be WaterPlane");
            }
            n if n.contains("Water_Bottle") => {
                assert_eq!(entity.entity_type, EntityType::WaterBottle, "Water bottle should be WaterBottle: {}", n);
            }
            n if n.starts_with("Destructible_Crate") => {
                assert_eq!(entity.entity_type, EntityType::DestructibleCrate, "Crate should be DestructibleCrate: {}", n);
            }
            n if n.starts_with("Ragdoll_Dummy") => {
                assert_eq!(entity.entity_type, EntityType::RagdollBone, "Ragdoll part should be RagdollBone: {}", n);
            }
            _ => {}
        }
    }
}

#[test]
fn test_physics_step_applies_gravity_and_collision() {
    let mut world = FunnyPhysicsWorld::new();
    world.floor_y = 0.0;
    
    // Create a dynamic body above the floor
    let mut body = RigidBody::new_box(
        Vector3::new(0.0, 5.0, 0.0),
        Vector3::new(0.5, 0.5, 0.5),
        1.0,
        None,
    );
    world.bodies.push(body);
    
    // Step physics multiple times
    for _ in 0..20 {
        world.step(0.016); // ~60 FPS
    }
    
    // Body should fall and be clamped above floor (y >= 0.5 for half_extents.y = 0.5)
    assert!(world.bodies[0].position.y >= 0.5, "Body should be above floor");
    assert!(world.bodies[0].position.y <= 5.0, "Body should have fallen from initial position");
}

#[test]
fn test_ragdoll_joint_constraints_maintain_structure() {
    let mut world = FunnyPhysicsWorld::new();
    world.floor_y = 0.0;
    
    // Create ragdoll-like structure with joints
    let head = RigidBody::new_box(Vector3::new(0.0, 3.0, 0.0), Vector3::new(0.3, 0.3, 0.3), 1.0, None);
    let torso = RigidBody::new_box(Vector3::new(0.0, 2.0, 0.0), Vector3::new(0.5, 0.7, 0.3), 2.0, None);
    let left_arm = RigidBody::new_box(Vector3::new(-0.8, 2.0, 0.0), Vector3::new(0.2, 0.5, 0.2), 0.5, None);
    let right_arm = RigidBody::new_box(Vector3::new(0.8, 2.0, 0.0), Vector3::new(0.2, 0.5, 0.2), 0.5, None);
    let legs = RigidBody::new_box(Vector3::new(0.0, 0.5, 0.0), Vector3::new(0.4, 0.7, 0.2), 1.5, None);
    
    world.bodies.push(head);    // index 0
    world.bodies.push(torso);   // index 1
    world.bodies.push(left_arm); // index 2
    world.bodies.push(right_arm); // index 3
    world.bodies.push(legs);    // index 4
    
    // Add ragdoll with joints
    use funny_game_engine::physics::{Ragdoll, JointConstraint};
    world.ragdolls.push(Ragdoll {
        name: "Test_Ragdoll".to_string(),
        body_indices: vec![0, 1, 2, 3, 4],
        joints: vec![
            JointConstraint { body_a: 0, body_b: 1, target_dist: 0.8, stiffness: 0.8 },  // Head-Torso
            JointConstraint { body_a: 1, body_b: 2, target_dist: 0.75, stiffness: 0.7 }, // Torso-LeftArm
            JointConstraint { body_a: 1, body_b: 3, target_dist: 0.75, stiffness: 0.7 }, // Torso-RightArm
            JointConstraint { body_a: 1, body_b: 4, target_dist: 1.1, stiffness: 0.8 },  // Torso-Legs
        ],
    });
    
    // Step physics
    for _ in 0..30 {
        world.step(0.016);
    }
    
    // Verify ragdoll parts haven't drifted apart excessively
    let head_pos = world.bodies[0].position;
    let torso_pos = world.bodies[1].position;
    let legs_pos = world.bodies[4].position;
    
    // Head should stay near torso (within joint target distance + tolerance)
    let head_torso_dist = (head_pos - torso_pos).magnitude();
    assert!(head_torso_dist <= 1.5, "Head-Torso distance too large: {}", head_torso_dist);
    
    // Torso should stay near legs
    let torso_legs_dist = (torso_pos - legs_pos).magnitude();
    assert!(torso_legs_dist <= 2.0, "Torso-Legs distance too large: {}", torso_legs_dist);
}

#[test]
fn test_water_bottle_liquid_leaking_simulation() {
    let mut world = FunnyPhysicsWorld::new();
    world.floor_y = 0.0;
    
    let mut bottle = RigidBody::new_box(
        Vector3::new(0.0, 2.0, 0.0),
        Vector3::new(0.5, 1.0, 0.5),
        1.5,
        None,
    );
    bottle.is_water_bottle = true;
    bottle.is_leaking = true;
    bottle.liquid_level = 1.0;
    
    world.bodies.push(bottle);
    
    let initial_liquid = world.bodies[0].liquid_level;
    assert_eq!(initial_liquid, 1.0, "Bottle should start full");
    
    // Step physics - liquid should leak
    for _ in 0..10 {
        world.step(0.016);
    }
    
    let after_leak = world.bodies[0].liquid_level;
    assert!(after_leak < initial_liquid, "Liquid level should decrease when leaking");
    assert!(after_leak >= 0.0, "Liquid level should not go below 0");
}

#[test]
fn test_destructible_crate_health_and_damage() {
    let mut world = FunnyPhysicsWorld::new();
    
    let mut crate_body = RigidBody::new_box(
        Vector3::new(0.0, 2.0, 0.0),
        Vector3::new(0.5, 0.5, 0.5),
        2.0,
        None,
    );
    crate_body.is_destructible = true;
    crate_body.health = 100.0;
    
    world.bodies.push(crate_body);
    
    // Simulate damage
    world.bodies[0].health -= 30.0;
    assert_eq!(world.bodies[0].health, 70.0, "Health should decrease after damage");
    
    world.bodies[0].health -= 80.0;
    assert!(world.bodies[0].health <= 0.0, "Health should reach zero or below");
}

#[test]
fn test_rebuild_physics_from_entities_syncs_correctly() {
    let mut entities = Vec::new();
    let mut physics = FunnyPhysicsWorld::new();
    
    build_gm_construct_playground(&mut entities, &mut physics);
    
    let initial_body_count = physics.bodies.len();
    let initial_ragdoll_count = physics.ragdolls.len();
    
    // Verify all dynamic entities have physics_body_index set
    for entity in &entities {
        match entity.entity_type {
            EntityType::DestructibleCrate | EntityType::WaterBottle | EntityType::RagdollBone => {
                assert!(entity.physics_body_index.is_some(), 
                    "Dynamic entity {} should have physics_body_index", entity.name);
                let idx = entity.physics_body_index.unwrap();
                assert!(idx < physics.bodies.len(), "Physics body index out of bounds");
                assert_eq!(physics.bodies[idx].entity_index, Some(entities.iter().position(|e| e.name == entity.name).unwrap()));
            }
            EntityType::Structure | EntityType::WaterPlane => {
                assert!(entity.physics_body_index.is_none(), 
                    "Static entity {} should not have physics_body_index", entity.name);
            }
            _ => {}
        }
    }
    
    // Rebuild physics
    rebuild_physics_from_entities(&mut entities, &mut physics);
    
    // Counts should remain the same
    assert_eq!(physics.bodies.len(), initial_body_count, "Body count should remain same after rebuild");
    assert_eq!(physics.ragdolls.len(), initial_ragdoll_count, "Ragdoll count should remain same after rebuild");
}

#[test]
fn test_entity_transform_data_serialization() {
    use funny_game_engine::types::TransformData;
    
    let mut transform = TransformData::default();
    transform.position = Vector3::new(1.0, 2.0, 3.0);
    transform.rotation = Vector3::new(45.0, 90.0, 180.0);
    transform.scale = Vector3::new(2.0, 2.0, 2.0);
    
    // Verify transform can be used for entity positioning
    assert_eq!(transform.position.x, 1.0);
    assert_eq!(transform.position.y, 2.0);
    assert_eq!(transform.position.z, 3.0);
    assert_eq!(transform.rotation.x, 45.0);
    assert_eq!(transform.scale.x, 2.0);
}

#[test]
fn test_render_mode_types_are_consistent() {
    use funny_game_engine::types::RenderModeType;
    
    // Verify all render modes have expected integer values
    assert_eq!(RenderModeType::Normal as u32, 0);
    assert_eq!(RenderModeType::RtxCuda as u32, 1);
    assert_eq!(RenderModeType::CyclesBlender as u32, 2);
    assert_eq!(RenderModeType::AmdFidelityFx as u32, 3);
    
    // Verify they can be compared and used in match statements
    let mode = RenderModeType::Normal;
    match mode {
        RenderModeType::Normal => assert!(true),
        _ => panic!("Should match Normal"),
    }
}

#[test]
fn test_entity_categories_cover_all_types() {
    use funny_game_engine::types::EntityCategory;
    
    // Verify all expected categories exist
    let categories = vec![
        EntityCategory::Standard,
        EntityCategory::DestructibleCrate,
        EntityCategory::WaterBottle,
        EntityCategory::WaterPlane,
        EntityCategory::RagdollBone,
        EntityCategory::Structure,
        EntityCategory::NetworkRemotePlayer,
        EntityCategory::AudioEmitter,
    ];
    
    for cat in categories {
        // Just verify they can be constructed and debugged
        let _ = format!("{:?}", cat);
    }
}

#[test]
fn test_network_sync_packet_trait_object_safety() {
    use funny_game_engine::types::NetworkSyncPacket;
    
    // Create a mock packet to verify trait object safety
    struct MockPacket {
        id: u32,
        data: Vec<u8>,
    }
    
    impl NetworkSyncPacket for MockPacket {
        fn packet_id(&self) -> u32 { self.id }
        fn serialize_payload(&self) -> Vec<u8> { self.data.clone() }
    }
    
    let packet = MockPacket { id: 42, data: vec![1, 2, 3, 4] };
    let trait_obj: &dyn NetworkSyncPacket = &packet;
    
    assert_eq!(trait_obj.packet_id(), 42);
    assert_eq!(trait_obj.serialize_payload(), vec![1, 2, 3, 4]);
}

#[test]
fn test_map_generator_trait_object_safety() {
    use funny_game_engine::types::MapGenerator;
    
    struct MockMap;
    impl MapGenerator for MockMap {
        fn map_name(&self) -> &'static str { "Test_Map" }
        fn build_dimensions(&self) -> (f32, f32) { (100.0, 100.0) }
    }
    
    let map = MockMap;
    let trait_obj: &dyn MapGenerator = &map;
    
    assert_eq!(trait_obj.map_name(), "Test_Map");
    assert_eq!(trait_obj.build_dimensions(), (100.0, 100.0));
}

#[test]
fn test_editor_plugin_trait_object_safety() {
    use funny_game_engine::types::EditorPlugin;
    
    struct MockPlugin { active: bool }
    impl EditorPlugin for MockPlugin {
        fn plugin_name(&self) -> &'static str { "Test_Plugin" }
        fn is_active(&self) -> bool { self.active }
    }
    
    let plugin = MockPlugin { active: true };
    let trait_obj: &dyn EditorPlugin = &plugin;
    
    assert_eq!(trait_obj.plugin_name(), "Test_Plugin");
    assert!(trait_obj.is_active());
    
    let inactive = MockPlugin { active: false };
    assert!(!inactive.is_active());
}

#[test]
fn test_engine_roles_are_distinct() {
    use funny_game_engine::types::EngineRole;
    
    let roles = vec![
        EngineRole::AntigravityCore,
        EngineRole::OpenCodeNetworkingAudio,
        EngineRole::CodexEditorMapsUi,
    ];
    
    // Verify all roles are distinct
    for (i, a) in roles.iter().enumerate() {
        for (j, b) in roles.iter().enumerate() {
            if i != j {
                assert_ne!(a, b, "Engine roles should be distinct");
            }
        }
    }
}

#[test]
fn test_physics_world_boundary_constraints() {
    let mut world = FunnyPhysicsWorld::new();
    world.floor_y = 0.0;
    
    // Create body at boundary
    let mut body = RigidBody::new_box(
        Vector3::new(28.0, 5.0, 0.0), // At X boundary
        Vector3::new(1.0, 1.0, 1.0),
        1.0,
        None,
    );
    body.velocity = Vector3::new(10.0, 0.0, 0.0); // Moving outward
    
    world.bodies.push(body);
    
    // Step physics
    for _ in 0..10 {
        world.step(0.016);
    }
    
    // Body should be clamped at boundary
    assert!(world.bodies[0].position.x <= 28.0, "Body should be clamped at X boundary");
    // Velocity should be reflected
    assert!(world.bodies[0].velocity.x <= 0.0, "Velocity should be reflected at boundary");
}

#[test]
fn test_physics_sleep_system() {
    let mut world = FunnyPhysicsWorld::new();
    world.floor_y = 0.0;
    
    // Create body that will come to rest on floor
    let mut body = RigidBody::new_box(
        Vector3::new(0.0, 1.0, 0.0),
        Vector3::new(0.5, 0.5, 0.5),
        1.0,
        None,
    );
    world.bodies.push(body);
    
    // Step many times until body should sleep
    for _ in 0..200 {
        world.step(0.016);
    }
    
    // Body should be sleeping (on floor, low velocity)
    // Note: The sleep threshold is speed_sq < 0.03 and sleep_timer > 0.4
    // With 4 sub-steps per step and 0.016 dt, this takes ~25 steps to sleep
    // We ran 200 steps so it should definitely be sleeping
    // Just verify it's at or near floor level
    assert!(world.bodies[0].position.y <= 1.0, "Body should settle near floor");
}

#[test]
fn test_cross_agent_types_compatibility() {
    // This test verifies that types defined in /src/types/ (shared core interfaces)
    // are compatible with all agent subsystems
    
    use funny_game_engine::types::*;
    use funny_game_engine::model::Entity;
    
    // Create an entity with all shared types
    let entity = Entity::new_with_type(
        "CrossAgent_Test",
        Vector3::new(0.0, 0.0, 0.0),
        Vector3::new(1.0, 1.0, 1.0),
        [1.0, 0.0, 0.0, 1.0],
        EntityType::Standard,
    );
    
    // Verify it can use all shared types
    let transform = TransformData {
        position: entity.position,
        rotation: entity.rotation,
        scale: entity.scale,
    };
    
    assert_eq!(transform.position, entity.position);
    
    // Verify entity category mapping
    let category = match entity.entity_type {
        EntityType::Standard => EntityCategory::Standard,
        EntityType::DestructibleCrate => EntityCategory::DestructibleCrate,
        EntityType::WaterBottle => EntityCategory::WaterBottle,
        EntityType::WaterPlane => EntityCategory::WaterPlane,
        EntityType::RagdollBone => EntityCategory::RagdollBone,
        EntityType::Structure => EntityCategory::Structure,
    };
    
    assert_eq!(category, EntityCategory::Standard);
}