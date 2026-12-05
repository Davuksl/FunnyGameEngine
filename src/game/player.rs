//! First-person player movement in the classic arena-shooter style:
//! ground friction + acceleration, capped air acceleration (which is what makes
//! air strafing and bunny hopping work), jump buffering, crouch / crouch-jump,
//! step-up for stairs and ground snapping on the way down.

use crate::physics::{aabb_overlap, FunnyPhysicsWorld};
use cgmath::*;

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct PlayerInput {
    pub forward: bool,
    pub back: bool,
    pub left: bool,
    pub right: bool,
    pub jump_held: bool,
    pub crouch: bool,
    pub walk: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MovementSettings {
    pub gravity: f32,
    pub run_speed: f32,
    pub walk_speed: f32,
    pub crouch_speed: f32,
    pub ground_accel: f32,
    pub air_accel: f32,
    /// Max speed you can *add* along your wish direction while airborne.
    /// Small on purpose: turning your view while strafing is how you gain speed.
    pub air_wish_cap: f32,
    pub friction: f32,
    pub stop_speed: f32,
    pub jump_speed: f32,
    pub step_height: f32,
    /// Holding jump re-jumps on landing (no frame-perfect timing needed).
    pub auto_hop: bool,
    pub jump_buffer_time: f32,
}

impl Default for MovementSettings {
    fn default() -> Self {
        Self {
            gravity: 20.0,
            run_speed: 6.5,
            walk_speed: 3.2,
            crouch_speed: 2.6,
            ground_accel: 10.0,
            air_accel: 12.0,
            air_wish_cap: 0.75,
            friction: 6.0,
            stop_speed: 2.0,
            jump_speed: 6.8,
            step_height: 0.45,
            auto_hop: true,
            jump_buffer_time: 0.12,
        }
    }
}

pub const PLAYER_HALF_WIDTH: f32 = 0.38;
pub const STAND_HALF_HEIGHT: f32 = 0.9;
pub const CROUCH_HALF_HEIGHT: f32 = 0.55;
const EYE_BELOW_TOP: f32 = 0.12;
const SKIN: f32 = 0.001;
const MAX_MOVE_PER_SUBSTEP: f32 = 0.2;

#[derive(Debug, Clone)]
pub struct Player {
    /// Centre of the collision box.
    pub position: Vector3<f32>,
    pub velocity: Vector3<f32>,
    pub on_ground: bool,
    pub crouched: bool,
    pub settings: MovementSettings,
    jump_buffer: f32,
    /// Body that the player is carrying; it is not solid to the player.
    pub ignore_body: Option<usize>,
    /// Vertical speed at the last landing (positive number), for camera kick / sounds.
    pub last_landing_speed: f32,
    landed_this_tick: bool,
}

impl Player {
    pub fn new(feet: Vector3<f32>) -> Self {
        Self {
            position: feet + Vector3::new(0.0, STAND_HALF_HEIGHT, 0.0),
            velocity: Vector3::zero(),
            on_ground: false,
            crouched: false,
            settings: MovementSettings::default(),
            jump_buffer: 0.0,
            ignore_body: None,
            last_landing_speed: 0.0,
            landed_this_tick: false,
        }
    }

    pub fn half_extents(&self) -> Vector3<f32> {
        Vector3::new(PLAYER_HALF_WIDTH, self.half_height(), PLAYER_HALF_WIDTH)
    }

    fn half_height(&self) -> f32 {
        if self.crouched {
            CROUCH_HALF_HEIGHT
        } else {
            STAND_HALF_HEIGHT
        }
    }

    pub fn eye(&self) -> Vector3<f32> {
        self.position + Vector3::new(0.0, self.half_height() - EYE_BELOW_TOP, 0.0)
    }

    pub fn feet(&self) -> Vector3<f32> {
        self.position - Vector3::new(0.0, self.half_height(), 0.0)
    }

    pub fn horizontal_speed(&self) -> f32 {
        Vector3::new(self.velocity.x, 0.0, self.velocity.z).magnitude()
    }

    pub fn landed_this_tick(&self) -> bool {
        self.landed_this_tick
    }

    /// Call on the *press* of the jump key. Buffered so an early press still counts.
    pub fn queue_jump(&mut self) {
        self.jump_buffer = self.settings.jump_buffer_time;
    }

    pub fn teleport(&mut self, feet: Vector3<f32>) {
        self.crouched = false;
        self.position = feet + Vector3::new(0.0, STAND_HALF_HEIGHT, 0.0);
        self.velocity = Vector3::zero();
        self.on_ground = false;
        self.jump_buffer = 0.0;
    }

    /// Advance one tick. `yaw` is the view yaw in radians (same convention as the camera).
    pub fn update(&mut self, dt: f32, input: &PlayerInput, yaw: f32, world: &mut FunnyPhysicsWorld) {
        if dt <= 0.0 {
            return;
        }
        self.landed_this_tick = false;
        self.jump_buffer = (self.jump_buffer - dt).max(0.0);

        self.update_crouch(input.crouch, world);

        // --- Jumping ------------------------------------------------------
        let wants_jump = self.jump_buffer > 0.0 || (self.settings.auto_hop && input.jump_held);
        let mut jumped = false;
        if self.on_ground && wants_jump {
            self.velocity.y = self.settings.jump_speed;
            self.on_ground = false;
            self.jump_buffer = 0.0;
            jumped = true;
        }

        // --- Wish direction -----------------------------------------------
        let (sin_y, cos_y) = yaw.sin_cos();
        let forward = Vector3::new(cos_y, 0.0, sin_y);
        let right = Vector3::new(-sin_y, 0.0, cos_y);
        let mut wish = Vector3::zero();
        if input.forward {
            wish += forward;
        }
        if input.back {
            wish -= forward;
        }
        if input.right {
            wish += right;
        }
        if input.left {
            wish -= right;
        }
        let (wish_dir, has_wish) = if wish.magnitude2() > 1e-6 {
            (wish.normalize(), true)
        } else {
            (Vector3::zero(), false)
        };
        let max_speed = if self.crouched {
            self.settings.crouch_speed
        } else if input.walk {
            self.settings.walk_speed
        } else {
            self.settings.run_speed
        };
        let wish_speed = if has_wish { max_speed } else { 0.0 };

        // --- Friction + acceleration ---------------------------------------
        if self.on_ground {
            // Skipping friction on the jump tick is what lets a well-timed hop keep its speed.
            if !jumped {
                self.apply_friction(dt);
            }
            accelerate(&mut self.velocity, wish_dir, wish_speed, wish_speed, self.settings.ground_accel, dt);
        } else {
            let capped = wish_speed.min(self.settings.air_wish_cap);
            accelerate(&mut self.velocity, wish_dir, capped, wish_speed, self.settings.air_accel, dt);
        }

        // --- Gravity (half before, half after the move: exact for constant g) ---
        if !self.on_ground {
            self.velocity.y -= self.settings.gravity * dt * 0.5;
        }

        let was_on_ground = self.on_ground;
        self.move_and_collide(dt, world);

        if !self.on_ground {
            self.velocity.y -= self.settings.gravity * dt * 0.5;
        }

        // Stick to the ground walking down stairs / off small ledges.
        if was_on_ground && !self.on_ground && !jumped && self.velocity.y <= 0.0 {
            self.snap_down(world);
        }
    }

    fn apply_friction(&mut self, dt: f32) {
        let speed = self.horizontal_speed();
        if speed < 1e-4 {
            self.velocity.x = 0.0;
            self.velocity.z = 0.0;
            return;
        }
        let control = speed.max(self.settings.stop_speed);
        let drop = control * self.settings.friction * dt;
        let scale = (speed - drop).max(0.0) / speed;
        self.velocity.x *= scale;
        self.velocity.z *= scale;
    }

    fn update_crouch(&mut self, want: bool, world: &FunnyPhysicsWorld) {
        let delta = STAND_HALF_HEIGHT - CROUCH_HALF_HEIGHT;
        if want && !self.crouched {
            self.crouched = true;
            if self.on_ground {
                self.position.y -= delta; // keep feet planted
            } else {
                self.position.y += delta; // pull legs up mid-air (crouch jump)
            }
        } else if !want && self.crouched {
            let new_center = if self.on_ground {
                self.position + Vector3::new(0.0, delta, 0.0)
            } else {
                self.position - Vector3::new(0.0, delta, 0.0)
            };
            let half = Vector3::new(PLAYER_HALF_WIDTH, STAND_HALF_HEIGHT, PLAYER_HALF_WIDTH);
            if !self.blocked(world, new_center, half) {
                self.crouched = false;
                self.position = new_center;
            }
        }
    }

    /// Does a box at `center` overlap anything solid?
    fn blocked(&self, world: &FunnyPhysicsWorld, center: Vector3<f32>, half: Vector3<f32>) -> bool {
        if center.y - half.y < world.floor_y - SKIN {
            return true;
        }
        world
            .static_colliders
            .iter()
            .any(|s| aabb_overlap(center, half, s.center, s.half_extents).is_some())
            || world.bodies.iter().enumerate().any(|(i, b)| {
                Some(i) != self.ignore_body
                    && b.mass > 0.0
                    && aabb_overlap(center, half, b.position, b.half_extents()).is_some()
            })
    }

    fn move_and_collide(&mut self, dt: f32, world: &mut FunnyPhysicsWorld) {
        let half = self.half_extents();
        // Props we're already overlapping (something landed on us) are ignored,
        // so we can always walk out instead of getting stuck.
        let stuck_in: Vec<usize> = world
            .bodies
            .iter()
            .enumerate()
            .filter(|(_, b)| aabb_overlap(self.position, half, b.position, b.half_extents()).is_some())
            .map(|(i, _)| i)
            .collect();

        let displacement = self.velocity * dt;
        let steps = ((displacement.magnitude() / MAX_MOVE_PER_SUBSTEP).ceil() as usize).max(1);
        let sub = displacement / steps as f32;
        self.on_ground = false;

        for _ in 0..steps {
            for axis in [0usize, 2] {
                if sub[axis] != 0.0 {
                    self.move_horizontal(axis, sub[axis], world, &stuck_in);
                }
            }
            self.move_vertical(sub.y, world, &stuck_in);
        }
        // Standing still on something still counts as grounded.
        if !self.on_ground && self.velocity.y <= 0.0 {
            let probe = self.position - Vector3::new(0.0, 0.02, 0.0);
            if self.overlap_any(world, probe, half, &stuck_in).is_some() {
                self.on_ground = true;
                self.velocity.y = self.velocity.y.max(0.0);
            }
        }

        let bound = world.bounds + 1.0;
        self.position.x = self.position.x.clamp(-bound, bound);
        self.position.z = self.position.z.clamp(-bound, bound);
    }

    /// First overlapping solid: (min corner, max corner, dynamic body index).
    fn overlap_any(
        &self,
        world: &FunnyPhysicsWorld,
        center: Vector3<f32>,
        half: Vector3<f32>,
        skip: &[usize],
    ) -> Option<(Vector3<f32>, Vector3<f32>, Option<usize>)> {
        let mut best: Option<(Vector3<f32>, Vector3<f32>, Option<usize>, f32)> = None;
        let mut consider = |c: Vector3<f32>, h: Vector3<f32>, body: Option<usize>| {
            if let Some((_, depth)) = aabb_overlap(center, half, c, h) {
                if best.map_or(true, |b| depth > b.3) {
                    best = Some((c - h, c + h, body, depth));
                }
            }
        };
        for s in &world.static_colliders {
            consider(s.center, s.half_extents, None);
        }
        for (i, b) in world.bodies.iter().enumerate() {
            if Some(i) == self.ignore_body || b.mass <= 0.0 || skip.contains(&i) {
                continue;
            }
            consider(b.position, b.half_extents(), Some(i));
        }
        best.map(|(min, max, body, _)| (min, max, body))
    }

    fn move_horizontal(&mut self, axis: usize, amount: f32, world: &mut FunnyPhysicsWorld, skip: &[usize]) {
        let half = self.half_extents();
        let mut target = self.position;
        target[axis] += amount;

        let Some((min, max, body)) = self.overlap_any(world, target, half, skip) else {
            self.position = target;
            return;
        };

        // Try stepping up onto it (stairs, curbs, a flat crate).
        if self.on_ground_or_recent() {
            let lift = max.y - (target.y - half.y);
            if lift > 0.0 && lift <= self.settings.step_height {
                let stepped = target + Vector3::new(0.0, lift + SKIN, 0.0);
                if self.overlap_any(world, stepped, half, skip).is_none() {
                    self.position = stepped;
                    self.on_ground = true;
                    return;
                }
            }
        }

        // Blocked: slide flush against it and kill velocity into the surface.
        if amount > 0.0 {
            target[axis] = min[axis] - half[axis] - SKIN;
        } else {
            target[axis] = max[axis] + half[axis] + SKIN;
        }
        if self.overlap_any(world, target, half, skip).is_none() {
            self.position = target;
        }
        let v_into = self.velocity[axis];
        self.velocity[axis] = 0.0;

        // Shove props we walk into.
        if let Some(i) = body {
            let mut push = Vector3::zero();
            push[axis] = v_into * 0.6;
            let b = &mut world.bodies[i];
            b.apply_impulse(push * b.mass.min(4.0));
        }
    }

    fn on_ground_or_recent(&self) -> bool {
        // `on_ground` is cleared at the start of a move; use vertical velocity as the tie-breaker.
        self.on_ground || self.velocity.y <= 0.0
    }

    fn move_vertical(&mut self, amount: f32, world: &mut FunnyPhysicsWorld, skip: &[usize]) {
        let half = self.half_extents();
        let mut target = self.position;
        target.y += amount;

        // Floor plane
        if target.y - half.y < world.floor_y {
            target.y = world.floor_y + half.y;
            self.land();
            self.position = target;
            return;
        }

        let Some((min, max, _)) = self.overlap_any(world, target, half, skip) else {
            self.position = target;
            return;
        };
        if amount < 0.0 {
            target.y = max.y + half.y + SKIN;
            self.land();
        } else {
            target.y = min.y - half.y - SKIN;
            self.velocity.y = self.velocity.y.min(0.0); // bonk
        }
        if self.overlap_any(world, target, half, skip).is_none() {
            self.position = target;
        }
    }

    fn land(&mut self) {
        if self.velocity.y < 0.0 {
            if !self.on_ground {
                self.last_landing_speed = -self.velocity.y;
                self.landed_this_tick = true;
            }
            self.velocity.y = 0.0;
        }
        self.on_ground = true;
    }

    fn snap_down(&mut self, world: &FunnyPhysicsWorld) {
        let half = self.half_extents();
        let step = self.settings.step_height;
        let mut probe = self.position;
        let increments = 8;
        for _ in 0..increments {
            probe.y -= step / increments as f32;
            if probe.y - half.y < world.floor_y {
                self.position.y = world.floor_y + half.y;
                self.on_ground = true;
                self.velocity.y = 0.0;
                return;
            }
            if let Some((_, max, _)) = self.overlap_any(world, probe, half, &[]) {
                self.position.y = max.y + half.y + SKIN;
                self.on_ground = true;
                self.velocity.y = 0.0;
                return;
            }
        }
    }
}

/// Add speed along `dir` until the component along it reaches `cap`.
/// `accel_speed` scales how fast that happens.
fn accelerate(velocity: &mut Vector3<f32>, dir: Vector3<f32>, cap: f32, accel_speed: f32, accel: f32, dt: f32) {
    if cap <= 0.0 {
        return;
    }
    let current = velocity.dot(dir);
    let add = cap - current;
    if add <= 0.0 {
        return;
    }
    let gain = (accel * accel_speed * dt).min(add);
    *velocity += dir * gain;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::physics::{RigidBody, StaticBox};

    const DT: f32 = 1.0 / 120.0;

    fn run(player: &mut Player, world: &mut FunnyPhysicsWorld, input: PlayerInput, yaw: f32, seconds: f32) {
        for _ in 0..(seconds / DT).round() as usize {
            player.update(DT, &input, yaw, world);
        }
    }

    #[test]
    fn running_reaches_but_does_not_exceed_run_speed() {
        let mut world = FunnyPhysicsWorld::new();
        let mut p = Player::new(Vector3::zero());
        let input = PlayerInput { forward: true, ..Default::default() };
        run(&mut p, &mut world, input, 0.0, 2.0);
        let s = p.horizontal_speed();
        assert!((s - p.settings.run_speed).abs() < 0.05, "speed {s}");
        assert!(p.on_ground);
    }

    #[test]
    fn friction_stops_the_player() {
        let mut world = FunnyPhysicsWorld::new();
        let mut p = Player::new(Vector3::zero());
        run(&mut p, &mut world, PlayerInput { forward: true, ..Default::default() }, 0.0, 1.0);
        run(&mut p, &mut world, PlayerInput::default(), 0.0, 1.0);
        assert!(p.horizontal_speed() < 0.01);
    }

    #[test]
    fn jump_height_is_about_one_metre() {
        let mut world = FunnyPhysicsWorld::new();
        let mut p = Player::new(Vector3::zero());
        run(&mut p, &mut world, PlayerInput::default(), 0.0, 0.2);
        p.queue_jump();
        let mut peak: f32 = 0.0;
        for _ in 0..120 {
            p.update(DT, &PlayerInput::default(), 0.0, &mut world);
            peak = peak.max(p.feet().y);
        }
        assert!((peak - 1.156).abs() < 0.05, "peak {peak}");
        assert!(p.on_ground, "should have landed again");
    }

    #[test]
    fn air_strafing_gains_speed() {
        // Hold jump + strafe right while turning right: the classic bunny hop.
        let mut world = FunnyPhysicsWorld::new();
        world.bounds = 10_000.0;
        let mut p = Player::new(Vector3::zero());
        run(&mut p, &mut world, PlayerInput { forward: true, ..Default::default() }, 0.0, 1.0);
        let start = p.horizontal_speed();

        let input = PlayerInput { right: true, jump_held: true, ..Default::default() };
        let mut yaw = 0.0f32;
        for _ in 0..(4.0 / DT) as usize {
            // Turn so the strafe direction stays just ahead of the velocity.
            let vel_yaw = p.velocity.z.atan2(p.velocity.x);
            let speed = p.horizontal_speed().max(0.1);
            // Aim so the velocity component along the wish dir sits just below the cap,
            // leaving exactly one tick's worth of acceleration to add.
            let gain = p.settings.air_accel * p.settings.run_speed * DT;
            let ideal = ((p.settings.air_wish_cap - gain) / speed).clamp(-1.0, 1.0).acos();
            yaw = vel_yaw - std::f32::consts::FRAC_PI_2 + ideal;
            p.update(DT, &input, yaw, &mut world);
        }
        let _ = yaw;
        let end = p.horizontal_speed();
        assert!(end > start * 1.5, "bhop should build speed: {start} -> {end}");
    }

    #[test]
    fn walls_block_movement() {
        let mut world = FunnyPhysicsWorld::new();
        world.static_colliders.push(StaticBox::new(Vector3::new(3.0, 2.0, 0.0), Vector3::new(0.5, 2.0, 5.0)));
        let mut p = Player::new(Vector3::zero());
        run(&mut p, &mut world, PlayerInput { forward: true, ..Default::default() }, 0.0, 2.0);
        assert!(p.position.x <= 2.5 - PLAYER_HALF_WIDTH + 0.01, "x = {}", p.position.x);
    }

    #[test]
    fn climbs_stairs_but_not_walls() {
        let mut world = FunnyPhysicsWorld::new();
        world.bounds = 100.0;
        for k in 0..5 {
            let top = (k + 1) as f32 * 0.4;
            world.static_colliders.push(StaticBox::new(
                Vector3::new(2.0 + k as f32 * 0.6, top / 2.0, 0.0),
                Vector3::new(0.3, top / 2.0, 2.0),
            ));
        }
        // Landing at the top
        world.static_colliders.push(StaticBox::new(Vector3::new(10.0, 1.0, 0.0), Vector3::new(5.3, 1.0, 2.0)));
        let mut p = Player::new(Vector3::zero());
        run(&mut p, &mut world, PlayerInput { forward: true, ..Default::default() }, 0.0, 2.0);
        assert!((p.feet().y - 2.0).abs() < 0.05, "should be on top step, feet y = {}", p.feet().y);
    }

    #[test]
    fn crouch_fits_under_low_ceiling_and_stays_crouched() {
        let mut world = FunnyPhysicsWorld::new();
        // Ceiling at 1.4m: too low to stand, fine crouched (1.1m tall).
        world.static_colliders.push(StaticBox::new(Vector3::new(4.0, 2.4, 0.0), Vector3::new(2.0, 1.0, 2.0)));
        let mut p = Player::new(Vector3::zero());
        let crouch_fwd = PlayerInput { forward: true, crouch: true, ..Default::default() };
        run(&mut p, &mut world, crouch_fwd, 0.0, 2.0);
        assert!(p.position.x > 3.5 && p.position.x < 6.0, "should crawl under, x={}", p.position.x);
        run(&mut p, &mut world, PlayerInput::default(), 0.0, 0.2);
        assert!(p.crouched, "cannot stand up under the ceiling");
    }

    #[test]
    fn walking_into_crate_pushes_it() {
        let mut world = FunnyPhysicsWorld::new();
        world.bodies.push(RigidBody::new_box(Vector3::new(2.0, 0.5, 0.0), Vector3::new(0.5, 0.5, 0.5), 2.0, None));
        let mut p = Player::new(Vector3::zero());
        for _ in 0..240 {
            p.update(DT, &PlayerInput { forward: true, ..Default::default() }, 0.0, &mut world);
            world.step(DT);
        }
        assert!(world.bodies[0].position.x > 2.5, "crate x {}", world.bodies[0].position.x);
    }

    #[test]
    fn can_stand_on_a_crate() {
        let mut world = FunnyPhysicsWorld::new();
        world.bodies.push(RigidBody::new_box(Vector3::new(0.0, 0.5, 0.0), Vector3::new(0.6, 0.5, 0.6), 2.0, None));
        let mut p = Player::new(Vector3::new(0.0, 3.0, 0.0));
        for _ in 0..240 {
            p.update(DT, &PlayerInput::default(), 0.0, &mut world);
            world.step(DT);
        }
        assert!((p.feet().y - 1.0).abs() < 0.05, "feet y {}", p.feet().y);
        assert!(p.on_ground);
    }
}
