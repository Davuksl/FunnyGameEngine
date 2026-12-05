//! Headless end-to-end run of the actual game loop (no window / GPU).

use cgmath::{InnerSpace, Vector3};
use funny_game_engine::game::crate_rush::{CrateRush, PlayerView, RoundState};
use funny_game_engine::game::player::{Player, PlayerInput};
use funny_game_engine::model::EntityType;
use funny_game_engine::physics::FunnyPhysicsWorld;
use std::time::Instant;

const TICK: f32 = 1.0 / 120.0;

#[test]
fn sixty_seconds_of_chaos_stays_sane() {
    let mut entities = Vec::new();
    let mut physics = FunnyPhysicsWorld::new();
    let mut player = Player::new(Vector3::new(0.0, 0.0, 0.0));
    let mut game = CrateRush::new();
    game.start_round(&mut entities, &mut physics, &mut player);

    let roof_crates: Vec<u64> = entities
        .iter()
        .filter(|e| e.entity_type == EntityType::DestructibleCrate && e.position.y > 8.0)
        .map(|e| e.id)
        .collect();
    assert_eq!(roof_crates.len(), 2);

    let started = Instant::now();
    let mut yaw: f32 = -std::f32::consts::FRAC_PI_2;
    for tick in 0..(60.0 / TICK) as usize {
        // Run around in circles, hopping, punting and grabbing things.
        yaw += 0.01;
        let input = PlayerInput { forward: true, jump_held: tick % 400 < 200, ..Default::default() };
        let dir = Vector3::new(yaw.cos(), -0.2, yaw.sin()).normalize();
        if tick % 90 == 0 {
            game.primary_fire(0, player.eye(), dir, player.velocity, &entities, &mut physics);
        }
        if tick % 250 == 0 {
            game.toggle_grab(0, player.eye(), dir, &entities, &mut physics);
        }
        player.update(TICK, &input, yaw, &mut physics);
        physics.step(TICK);
        game.tick(TICK, &[PlayerView { id: 0, eye: player.eye(), dir }], &mut entities, &mut physics);
        player.ignore_body = game.held_body(0, &entities);
        for b in &physics.bodies {
            if let Some(e) = b.entity_index {
                entities[e].position = b.position;
            }
        }

        assert!(player.position.x.is_finite() && player.position.y.is_finite(), "player NaN at tick {tick}");
        assert!(player.feet().y >= -0.01, "player fell through the floor at tick {tick}");
        for b in &physics.bodies {
            assert!(b.position.magnitude().is_finite(), "body NaN at tick {tick}");
            assert!(b.position.y - b.half_extents().y >= -0.01, "body under the floor at tick {tick}");
        }
    }
    let elapsed = started.elapsed().as_secs_f32();
    println!("60s of game simulated in {elapsed:.2}s");
    assert!(elapsed < 60.0, "simulation slower than real time even in a test build");

    // The untouched roof crates must still be up there (static collision works).
    let on_roof = entities
        .iter()
        .filter(|e| roof_crates.contains(&e.id))
        .filter(|e| e.position.y > 8.0)
        .count();
    assert_eq!(on_roof, 2, "roof crates fell through the building");
    assert_eq!(game.state, RoundState::Playing);
}

#[test]
fn player_can_climb_the_stairs_to_the_roof() {
    let mut entities = Vec::new();
    let mut physics = FunnyPhysicsWorld::new();
    let mut player = Player::new(Vector3::new(0.0, 0.0, 0.0));
    let mut game = CrateRush::new();
    game.start_round(&mut entities, &mut physics, &mut player);

    // Bottom of the staircase, facing up it (+z).
    player.teleport(Vector3::new(-10.9, 0.0, -11.5));
    let fwd = PlayerInput { forward: true, ..Default::default() };
    // Walk up until we're on the top step (z 1.4 .. 2.0).
    for _ in 0..(4.0 / TICK) as usize {
        if player.position.z >= 1.6 {
            break;
        }
        player.update(TICK, &fwd, std::f32::consts::FRAC_PI_2, &mut physics);
        physics.step(TICK);
    }
    // Then turn west onto the roof.
    for _ in 0..(1.0 / TICK) as usize {
        player.update(TICK, &fwd, std::f32::consts::PI, &mut physics);
        physics.step(TICK);
    }
    assert!(player.feet().y > 7.9, "expected to be on the roof, feet y = {}", player.feet().y);
}
