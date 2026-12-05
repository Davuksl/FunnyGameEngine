use cgmath::*;
use std::collections::HashMap;

// ---------------------------------------------------------------------------
// Broad phase
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct SpatialHashGrid {
    pub cell_size: f32,
    cells: HashMap<(i32, i32, i32), Vec<usize>>,
}

impl SpatialHashGrid {
    pub fn new(cell_size: f32) -> Self {
        Self {
            cell_size: cell_size.max(0.1),
            cells: HashMap::new(),
        }
    }

    pub fn clear(&mut self) {
        self.cells.clear();
    }

    fn cell_coords(&self, pos: Vector3<f32>) -> (i32, i32, i32) {
        (
            (pos.x / self.cell_size).floor() as i32,
            (pos.y / self.cell_size).floor() as i32,
            (pos.z / self.cell_size).floor() as i32,
        )
    }

    /// Insert a point-sized entry (kept for callers that only track centres).
    pub fn insert(&mut self, body_idx: usize, pos: Vector3<f32>) {
        let key = self.cell_coords(pos);
        self.cells.entry(key).or_default().push(body_idx);
    }

    /// Insert a box into every cell it overlaps, so large props are found by
    /// small neighbours no matter where their centre is.
    pub fn insert_aabb(&mut self, body_idx: usize, center: Vector3<f32>, half: Vector3<f32>) {
        let (x0, y0, z0) = self.cell_coords(center - half);
        let (x1, y1, z1) = self.cell_coords(center + half);
        for x in x0..=x1 {
            for y in y0..=y1 {
                for z in z0..=z1 {
                    self.cells.entry((x, y, z)).or_default().push(body_idx);
                }
            }
        }
    }

    pub fn query_nearby(&self, pos: Vector3<f32>) -> Vec<usize> {
        let (cx, cy, cz) = self.cell_coords(pos);
        let mut nearby = Vec::new();
        for dx in -1..=1 {
            for dy in -1..=1 {
                for dz in -1..=1 {
                    if let Some(list) = self.cells.get(&(cx + dx, cy + dy, cz + dz)) {
                        nearby.extend_from_slice(list);
                    }
                }
            }
        }
        nearby
    }

    /// All entries whose cells overlap the given box, deduplicated.
    pub fn query_aabb(&self, center: Vector3<f32>, half: Vector3<f32>) -> Vec<usize> {
        let (x0, y0, z0) = self.cell_coords(center - half);
        let (x1, y1, z1) = self.cell_coords(center + half);
        let mut out = Vec::new();
        for x in x0..=x1 {
            for y in y0..=y1 {
                for z in z0..=z1 {
                    if let Some(list) = self.cells.get(&(x, y, z)) {
                        out.extend_from_slice(list);
                    }
                }
            }
        }
        out.sort_unstable();
        out.dedup();
        out
    }
}

// ---------------------------------------------------------------------------
// Shapes
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub enum ColliderType {
    Box { half_extents: Vector3<f32> },
    Sphere { radius: f32 },
    Plane { normal: Vector3<f32>, distance: f32 },
}

/// Immovable axis-aligned world geometry (buildings, ramps, pool walls...).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StaticBox {
    pub center: Vector3<f32>,
    pub half_extents: Vector3<f32>,
}

impl StaticBox {
    pub fn new(center: Vector3<f32>, half_extents: Vector3<f32>) -> Self {
        Self { center, half_extents }
    }
}

/// Minimum-translation overlap between two AABBs.
/// Returns (normal pointing from A towards B, penetration depth).
pub fn aabb_overlap(
    ca: Vector3<f32>,
    ha: Vector3<f32>,
    cb: Vector3<f32>,
    hb: Vector3<f32>,
) -> Option<(Vector3<f32>, f32)> {
    let d = cb - ca;
    let px = ha.x + hb.x - d.x.abs();
    let py = ha.y + hb.y - d.y.abs();
    let pz = ha.z + hb.z - d.z.abs();
    if px <= 0.0 || py <= 0.0 || pz <= 0.0 {
        return None;
    }
    let sign = |v: f32| if v < 0.0 { -1.0 } else { 1.0 };
    if py <= px && py <= pz {
        Some((Vector3::new(0.0, sign(d.y), 0.0), py))
    } else if px <= pz {
        Some((Vector3::new(sign(d.x), 0.0, 0.0), px))
    } else {
        Some((Vector3::new(0.0, 0.0, sign(d.z)), pz))
    }
}

/// Slab test. Returns entry distance along `dir` and the hit face normal.
pub fn ray_aabb(
    origin: Vector3<f32>,
    dir: Vector3<f32>,
    center: Vector3<f32>,
    half: Vector3<f32>,
) -> Option<(f32, Vector3<f32>)> {
    let min = center - half;
    let max = center + half;
    let mut t_enter = f32::NEG_INFINITY;
    let mut t_exit = f32::INFINITY;
    let mut normal = Vector3::zero();
    for axis in 0..3 {
        let (o, d, lo, hi) = (origin[axis], dir[axis], min[axis], max[axis]);
        if d.abs() < 1e-8 {
            if o < lo || o > hi {
                return None;
            }
            continue;
        }
        let mut t0 = (lo - o) / d;
        let mut t1 = (hi - o) / d;
        let mut n = -1.0;
        if t0 > t1 {
            std::mem::swap(&mut t0, &mut t1);
            n = 1.0;
        }
        if t0 > t_enter {
            t_enter = t0;
            normal = Vector3::zero();
            normal[axis] = n;
        }
        t_exit = t_exit.min(t1);
        if t_enter > t_exit {
            return None;
        }
    }
    if t_exit < 0.0 {
        return None;
    }
    Some((t_enter.max(0.0), normal))
}

// ---------------------------------------------------------------------------
// Bodies
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct RigidBody {
    pub position: Vector3<f32>,
    pub velocity: Vector3<f32>,
    pub rotation: Vector3<f32>, // Euler angles (deg), visual only - collision is axis aligned
    pub angular_velocity: Vector3<f32>,
    pub mass: f32,        // 0.0 = static/immovable
    pub restitution: f32, // bounciness (0.0 to 1.0)
    pub friction: f32,
    pub collider: ColliderType,
    pub is_sleeping: bool,
    pub sleep_timer: f32,
    pub ccd_enabled: bool,
    pub entity_index: Option<usize>, // maps back to Entity (index into the entity list)
    pub entity_id: Option<u64>,      // stable entity id, survives list reordering
    pub is_destructible: bool,
    pub health: f32,
    pub is_water_bottle: bool,
    pub liquid_level: f32, // 0.0 to 1.0
    pub is_leaking: bool,
    pub on_ground: bool,
    /// Held by a player tool: gravity is ignored while true.
    pub held: bool,
}

impl RigidBody {
    pub fn new_box(
        position: Vector3<f32>,
        half_extents: Vector3<f32>,
        mass: f32,
        entity_index: Option<usize>,
    ) -> Self {
        Self {
            position,
            velocity: Vector3::new(0.0, 0.0, 0.0),
            rotation: Vector3::new(0.0, 0.0, 0.0),
            angular_velocity: Vector3::new(0.0, 0.0, 0.0),
            mass,
            restitution: 0.3,
            friction: 0.6,
            collider: ColliderType::Box { half_extents },
            is_sleeping: false,
            sleep_timer: 0.0,
            ccd_enabled: true,
            entity_index,
            entity_id: None,
            is_destructible: false,
            health: 100.0,
            is_water_bottle: false,
            liquid_level: 0.85,
            is_leaking: false,
            on_ground: false,
            held: false,
        }
    }

    pub fn new_static_box(
        position: Vector3<f32>,
        half_extents: Vector3<f32>,
        entity_index: Option<usize>,
    ) -> Self {
        Self::new_box(position, half_extents, 0.0, entity_index)
    }

    pub fn half_extents(&self) -> Vector3<f32> {
        match self.collider {
            ColliderType::Box { half_extents } => Vector3::new(
                half_extents.x.abs(),
                half_extents.y.abs(),
                half_extents.z.abs(),
            ),
            ColliderType::Sphere { radius } => Vector3::new(radius, radius, radius),
            ColliderType::Plane { .. } => Vector3::new(0.5, 0.5, 0.5),
        }
    }

    pub fn inv_mass(&self) -> f32 {
        if self.mass > 0.0 {
            1.0 / self.mass
        } else {
            0.0
        }
    }

    pub fn wake(&mut self) {
        self.is_sleeping = false;
        self.sleep_timer = 0.0;
    }

    pub fn apply_impulse(&mut self, impulse: Vector3<f32>) {
        if self.mass > 0.0 {
            self.wake();
            self.velocity += impulse / self.mass;
            // Off-centre hit approximation: spin about the axis perpendicular to the push.
            let spin = Vector3::unit_y().cross(impulse) / self.mass;
            self.angular_velocity += spin * 0.6 + Vector3::new(0.0, impulse.x * 0.05, 0.0);
        }
    }
}

// Distance constraint for articulated Ragdoll joints
#[derive(Debug, Clone)]
pub struct JointConstraint {
    pub body_a: usize,
    pub body_b: usize,
    pub target_dist: f32,
    pub stiffness: f32,
    pub damping: f32,
}

impl JointConstraint {
    pub fn new(body_a: usize, body_b: usize, target_dist: f32, stiffness: f32) -> Self {
        Self {
            body_a,
            body_b,
            target_dist,
            stiffness,
            damping: 0.25,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Ragdoll {
    pub name: String,
    pub body_indices: Vec<usize>, // Head, Torso, LeftArm, RightArm, Legs
    pub joints: Vec<JointConstraint>,
}

// ---------------------------------------------------------------------------
// Particles
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct LiquidDroplet {
    pub position: Vector3<f32>,
    pub velocity: Vector3<f32>,
    pub life: f32,
    pub max_life: f32,
    pub radius: f32,
    pub color: [f32; 4],
}

#[derive(Debug, Clone)]
pub struct ParticlePool {
    pub droplets: Vec<LiquidDroplet>,
    pub max_particles: usize,
    seed: u32,
}

impl ParticlePool {
    pub fn new(max_particles: usize) -> Self {
        Self {
            droplets: Vec::with_capacity(max_particles),
            max_particles,
            seed: 0x9E37_79B9,
        }
    }

    fn rand(&mut self) -> f32 {
        // xorshift - deterministic and dependency free
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 17;
        self.seed ^= self.seed << 5;
        (self.seed as f32 / u32::MAX as f32) * 2.0 - 1.0
    }

    pub fn spawn_debris_burst(&mut self, origin: Vector3<f32>, count: usize) {
        self.spawn_burst(origin, count, [0.62, 0.44, 0.28, 1.0], 0.12, 4.5);
    }

    /// Generic radial burst, used for crate splinters and pool splashes.
    pub fn spawn_burst(
        &mut self,
        origin: Vector3<f32>,
        count: usize,
        color: [f32; 4],
        radius: f32,
        speed: f32,
    ) {
        for i in 0..count {
            if self.droplets.len() >= self.max_particles {
                break;
            }
            let angle = (i as f32) * (std::f32::consts::PI * 2.0 / count.max(1) as f32);
            let dir = Vector3::new(angle.cos(), 1.2, angle.sin()).normalize();
            let vel = dir * (speed + (i as f32 % 4.0) * 1.2 + self.rand() * 0.5);
            self.droplets.push(LiquidDroplet {
                position: origin + Vector3::new(angle.cos() * 0.2, 0.2, angle.sin() * 0.2),
                velocity: vel,
                life: 2.2,
                max_life: 2.2,
                radius,
                color,
            });
        }
    }

    pub fn spawn_spray(&mut self, origin: Vector3<f32>, initial_dir: Vector3<f32>, count: usize) {
        for _ in 0..count {
            if self.droplets.len() >= self.max_particles {
                break;
            }
            let spread_x = self.rand() * 0.4;
            let spread_z = self.rand() * 0.4;
            let speed = 3.0 + (self.rand() + 1.0) * 1.5;
            let vel = (initial_dir + Vector3::new(spread_x, 0.5, spread_z)).normalize() * speed;
            self.droplets.push(LiquidDroplet {
                position: origin,
                velocity: vel,
                life: 1.8,
                max_life: 1.8,
                radius: 0.08,
                color: [0.15, 0.6, 0.95, 0.8],
            });
        }
    }

    pub fn update(&mut self, dt: f32, floor_y: f32) {
        let gravity = Vector3::new(0.0, -14.0, 0.0);
        let mut i = 0;
        while i < self.droplets.len() {
            let d = &mut self.droplets[i];
            d.life -= dt;
            if d.life <= 0.0 {
                self.droplets.swap_remove(i);
                continue;
            }
            d.velocity += gravity * dt;
            d.position += d.velocity * dt;
            if d.position.y < floor_y + d.radius {
                d.position.y = floor_y + d.radius;
                d.velocity.y = -d.velocity.y * 0.25;
                d.velocity.x *= 0.7;
                d.velocity.z *= 0.7;
            }
            i += 1;
        }
    }
}

// ---------------------------------------------------------------------------
// World
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RayHit {
    pub distance: f32,
    pub point: Vector3<f32>,
    pub normal: Vector3<f32>,
    /// Index of the dynamic body hit, None for static geometry / floor.
    pub body: Option<usize>,
}

/// Spray rate for leaking bottles, in droplets per second (per bottle).
const LEAK_DROPLETS_PER_SECOND: f32 = 120.0;
const SLEEP_LINEAR: f32 = 0.08;
const SLEEP_ANGULAR: f32 = 0.2;
const SLEEP_TIME: f32 = 0.5;

pub struct FunnyPhysicsWorld {
    pub bodies: Vec<RigidBody>,
    pub ragdolls: Vec<Ragdoll>,
    pub static_colliders: Vec<StaticBox>,
    pub particles: ParticlePool,
    pub spatial_grid: SpatialHashGrid,
    pub gravity: Vector3<f32>,
    pub floor_y: f32,
    pub bounds: f32,
    pub enabled: bool,
    leak_accumulator: f32,
}

impl Default for FunnyPhysicsWorld {
    fn default() -> Self {
        Self::new()
    }
}

impl FunnyPhysicsWorld {
    pub fn new() -> Self {
        Self {
            bodies: Vec::new(),
            ragdolls: Vec::new(),
            static_colliders: Vec::new(),
            particles: ParticlePool::new(1024),
            spatial_grid: SpatialHashGrid::new(2.0),
            gravity: Vector3::new(0.0, -18.0, 0.0),
            floor_y: 0.0,
            bounds: 28.0,
            enabled: true,
            leak_accumulator: 0.0,
        }
    }

    /// Body index -> ragdoll id, so bones of one ragdoll don't collide with each other.
    fn ragdoll_membership(&self) -> Vec<Option<usize>> {
        let mut owner = vec![None; self.bodies.len()];
        for (r, doll) in self.ragdolls.iter().enumerate() {
            for &b in &doll.body_indices {
                if b < owner.len() {
                    owner[b] = Some(r);
                }
            }
        }
        owner
    }

    /// Is something directly underneath this body holding it up?
    fn has_support(&self, i: usize) -> bool {
        let b = &self.bodies[i];
        let h = b.half_extents();
        if b.position.y - h.y <= self.floor_y + 0.02 {
            return true;
        }
        let probe_c = b.position - Vector3::new(0.0, 0.03, 0.0);
        let probe_h = Vector3::new(h.x * 0.9, h.y, h.z * 0.9);
        if self
            .static_colliders
            .iter()
            .any(|s| aabb_overlap(probe_c, probe_h, s.center, s.half_extents).is_some())
        {
            return true;
        }
        self.bodies.iter().enumerate().any(|(j, o)| {
            j != i
                && o.position.y < b.position.y
                && aabb_overlap(probe_c, probe_h, o.position, o.half_extents()).is_some()
        })
    }

    pub fn step(&mut self, dt: f32) {
        if !self.enabled || dt <= 0.0 {
            return;
        }
        let dt = dt.min(0.05);

        self.step_effects(dt);

        // WARNING: Do not touch sub_steps = 4.
        // 3 causes ragdolls to achieve quantum tunneling into the backrooms.
        // 5 causes frametime to look like a mountain range on a CRT monitor.
        let sub_steps = 4;
        let sub_dt = dt / sub_steps as f32;
        let ragdoll_of = self.ragdoll_membership();

        for _ in 0..sub_steps {
            self.integrate(sub_dt);
            self.solve_joints(sub_dt);
            self.solve_static_contacts();
            self.solve_body_contacts(&ragdoll_of);
            self.update_sleep(sub_dt);
        }
    }

    /// Particles + leak spray only, bodies stay put. Network clients use this:
    /// their props are driven by the host's snapshots instead of simulated.
    pub fn step_effects(&mut self, dt: f32) {
        if dt <= 0.0 {
            return;
        }
        let dt = dt.min(0.05);
        self.particles.update(dt, self.floor_y);

        // Leak spray at a fixed rate so 30 fps and 240 fps make the same mess.
        // Hey networking dev: liquid_level is in the snapshot now - no more ghost puddles!
        self.leak_accumulator += dt;
        let interval = 1.0 / LEAK_DROPLETS_PER_SECOND;
        let sources: Vec<Vector3<f32>> = self
            .bodies
            .iter()
            .filter(|b| b.is_water_bottle && b.is_leaking && b.liquid_level > 0.0)
            .map(|b| b.position)
            .collect();
        while self.leak_accumulator >= interval {
            self.leak_accumulator -= interval;
            for pos in &sources {
                self.particles.spawn_spray(*pos, Vector3::new(0.0, -1.0, 0.0), 1);
            }
        }
    }

    /// Kinematic pusher (e.g. a remote player): shove overlapping props out sideways
    /// and hand them some of the pusher's velocity. Props the box stands on are left alone.
    pub fn push_with_box(&mut self, center: Vector3<f32>, half: Vector3<f32>, velocity: Vector3<f32>, ignore: Option<usize>) {
        for (i, body) in self.bodies.iter_mut().enumerate() {
            if body.mass <= 0.0 || Some(i) == ignore {
                continue;
            }
            let Some((n, depth)) = aabb_overlap(center, half, body.position, body.half_extents()) else {
                continue;
            };
            if n.y.abs() > 0.7 {
                continue; // standing on it / it's on our head
            }
            body.position += n * depth;
            let push = (velocity - body.velocity).dot(n);
            if push > 0.0 {
                body.velocity += n * push * 0.8;
            }
            body.wake();
        }
    }

    fn integrate(&mut self, dt: f32) {
        let gravity = self.gravity;
        let floor_y = self.floor_y;
        let bound = self.bounds;
        for body in self.bodies.iter_mut() {
            if body.mass <= 0.0 || body.is_sleeping {
                continue;
            }
            let h = body.half_extents();

            if !body.held {
                body.velocity += gravity * dt;
            }
            // Light air drag - "air viscosity made up by a sleepy developer at 3 AM"
            body.velocity *= (1.0 - 0.1 * dt).clamp(0.0, 1.0);

            // Ground friction (Coulomb style: deceleration = mu * g), framerate independent.
            if body.on_ground && !body.held {
                let horiz = Vector3::new(body.velocity.x, 0.0, body.velocity.z);
                let speed = horiz.magnitude();
                if speed > 0.0 {
                    let drop = body.friction * gravity.magnitude() * dt;
                    let scale = ((speed - drop).max(0.0)) / speed;
                    body.velocity.x *= scale;
                    body.velocity.z *= scale;
                }
                // Settle visual rotation towards the nearest resting orientation.
                let snap = |a: f32| (a / 90.0).round() * 90.0;
                let k = (10.0 * dt).min(1.0);
                body.rotation.x += (snap(body.rotation.x) - body.rotation.x) * k;
                body.rotation.z += (snap(body.rotation.z) - body.rotation.z) * k;
                body.angular_velocity *= (1.0 - 8.0 * dt).clamp(0.0, 1.0);
            } else {
                body.angular_velocity *= (1.0 - 0.45 * dt).clamp(0.0, 1.0);
            }

            body.position += body.velocity * dt;
            body.rotation += body.angular_velocity * dt * 57.2958;
            body.on_ground = false;

            if body.is_leaking && body.liquid_level > 0.0 {
                body.liquid_level = (body.liquid_level - 0.25 * dt).max(0.0);
            }

            // Floor plane
            if body.position.y - h.y < floor_y {
                body.position.y = floor_y + h.y;
                if body.velocity.y < 0.0 {
                    body.velocity.y = if body.velocity.y < -1.0 {
                        -body.velocity.y * body.restitution
                    } else {
                        0.0
                    };
                }
                body.on_ground = true;
            }

            // Playground boundaries
            for axis in [0usize, 2] {
                if body.position[axis] > bound {
                    body.position[axis] = bound;
                    body.velocity[axis] = -body.velocity[axis].abs() * body.restitution;
                } else if body.position[axis] < -bound {
                    body.position[axis] = -bound;
                    body.velocity[axis] = body.velocity[axis].abs() * body.restitution;
                }
            }
        }
    }

    fn solve_joints(&mut self, dt: f32) {
        for ragdoll in &self.ragdolls {
            for joint in &ragdoll.joints {
                let (a, b) = (joint.body_a, joint.body_b);
                if a >= self.bodies.len() || b >= self.bodies.len() || a == b {
                    continue;
                }
                let delta = self.bodies[b].position - self.bodies[a].position;
                let dist = delta.magnitude();
                if dist < 1e-4 {
                    continue;
                }
                let (wa, wb) = (self.bodies[a].inv_mass(), self.bodies[b].inv_mass());
                let w = wa + wb;
                if w <= 0.0 {
                    continue;
                }
                let n = delta / dist;
                let error = (dist - joint.target_dist) * joint.stiffness;
                let corr = n * error;
                // Damp relative velocity along the joint so limbs don't oscillate forever.
                let rel_v = (self.bodies[b].velocity - self.bodies[a].velocity).dot(n);
                let damp = n * rel_v * joint.damping;

                if wa > 0.0 {
                    let body = &mut self.bodies[a];
                    body.position += corr * (wa / w);
                    body.velocity += corr * (wa / w) / dt * 0.2 + damp * (wa / w);
                    body.wake();
                }
                if wb > 0.0 {
                    let body = &mut self.bodies[b];
                    body.position -= corr * (wb / w);
                    body.velocity -= corr * (wb / w) / dt * 0.2 + damp * (wb / w);
                    body.wake();
                }
            }
        }
    }

    fn solve_static_contacts(&mut self) {
        for body in self.bodies.iter_mut() {
            if body.mass <= 0.0 || body.is_sleeping {
                continue;
            }
            let h = body.half_extents();
            for s in &self.static_colliders {
                // normal points from the static box towards the body
                if let Some((n, depth)) = aabb_overlap(s.center, s.half_extents, body.position, h) {
                    body.position += n * depth;
                    resolve_against_static(body, n);
                }
            }
        }
    }

    fn solve_body_contacts(&mut self, ragdoll_of: &[Option<usize>]) {
        let count = self.bodies.len();
        self.spatial_grid.clear();
        for i in 0..count {
            let b = &self.bodies[i];
            self.spatial_grid.insert_aabb(i, b.position, b.half_extents());
        }

        for i in 0..count {
            let candidates = self
                .spatial_grid
                .query_aabb(self.bodies[i].position, self.bodies[i].half_extents());
            for j in candidates {
                if j <= i {
                    continue;
                }
                if ragdoll_of[i].is_some() && ragdoll_of[i] == ragdoll_of[j] {
                    continue;
                }
                let (pa, ha) = (self.bodies[i].position, self.bodies[i].half_extents());
                let (pb, hb) = (self.bodies[j].position, self.bodies[j].half_extents());
                let Some((n, depth)) = aabb_overlap(pa, ha, pb, hb) else {
                    continue;
                };

                let rel_v = self.bodies[j].velocity - self.bodies[i].velocity;
                let closing = -rel_v.dot(n);

                // A sleeping body stays asleep (acts static) unless hit with some force.
                let mut wa = self.bodies[i].inv_mass();
                let mut wb = self.bodies[j].inv_mass();
                if self.bodies[i].is_sleeping {
                    if closing > 0.5 && wb > 0.0 {
                        self.bodies[i].wake();
                    } else {
                        wa = 0.0;
                    }
                }
                if self.bodies[j].is_sleeping {
                    if closing > 0.5 && wa > 0.0 {
                        self.bodies[j].wake();
                    } else {
                        wb = 0.0;
                    }
                }
                let w = wa + wb;
                if w <= 0.0 {
                    continue;
                }

                // Positional correction, split by inverse mass
                let corr = n * (depth / w);
                self.bodies[i].position -= corr * wa;
                self.bodies[j].position += corr * wb;

                // Resting support flags
                if n.y > 0.7 {
                    self.bodies[j].on_ground = true;
                } else if n.y < -0.7 {
                    self.bodies[i].on_ground = true;
                }

                let vn = rel_v.dot(n);
                if vn < 0.0 {
                    let e = if vn < -1.0 {
                        self.bodies[i].restitution.min(self.bodies[j].restitution)
                    } else {
                        0.0
                    };
                    let jn = -(1.0 + e) * vn / w;
                    let mut impulse = n * jn;

                    // Coulomb friction along the tangent
                    let vt = rel_v - n * vn;
                    let vt_len = vt.magnitude();
                    if vt_len > 1e-5 {
                        let mu = (self.bodies[i].friction * self.bodies[j].friction).sqrt();
                        let jt = (vt_len / w).min(mu * jn);
                        impulse -= vt / vt_len * jt;
                    }

                    self.bodies[i].velocity -= impulse * wa;
                    self.bodies[j].velocity += impulse * wb;
                }
            }
        }
    }

    fn update_sleep(&mut self, dt: f32) {
        for i in 0..self.bodies.len() {
            if self.bodies[i].mass <= 0.0 {
                continue;
            }
            if self.bodies[i].is_sleeping {
                // Whatever we were resting on got removed or shoved away: wake up and fall.
                if !self.has_support(i) {
                    self.bodies[i].wake();
                }
                continue;
            }
            let b = &mut self.bodies[i];
            let quiet = b.velocity.magnitude2() < SLEEP_LINEAR * SLEEP_LINEAR
                && b.angular_velocity.magnitude2() < SLEEP_ANGULAR * SLEEP_ANGULAR;
            if quiet && b.on_ground && !b.held && !b.is_leaking {
                b.sleep_timer += dt;
                if b.sleep_timer > SLEEP_TIME {
                    b.is_sleeping = true;
                    b.velocity = Vector3::zero();
                    b.angular_velocity = Vector3::zero();
                }
            } else {
                b.sleep_timer = 0.0;
            }
        }
    }

    /// Closest hit along a ray against the floor, static geometry and bodies.
    /// `ignore` skips one body (e.g. the one the player is holding).
    pub fn raycast(
        &self,
        origin: Vector3<f32>,
        dir: Vector3<f32>,
        max_dist: f32,
        ignore: Option<usize>,
    ) -> Option<RayHit> {
        if dir.magnitude2() <= 0.0 {
            return None;
        }
        let dir = dir.normalize();
        let mut best: Option<RayHit> = None;
        let mut consider = |t: f32, n: Vector3<f32>, body: Option<usize>| {
            if t <= max_dist && best.map_or(true, |b| t < b.distance) {
                best = Some(RayHit { distance: t, point: origin + dir * t, normal: n, body });
            }
        };
        if dir.y < -1e-6 && origin.y > self.floor_y {
            consider((self.floor_y - origin.y) / dir.y, Vector3::unit_y(), None);
        }
        for s in &self.static_colliders {
            if let Some((t, n)) = ray_aabb(origin, dir, s.center, s.half_extents) {
                consider(t, n, None);
            }
        }
        for (i, b) in self.bodies.iter().enumerate() {
            if Some(i) == ignore || b.mass <= 0.0 {
                continue;
            }
            if let Some((t, n)) = ray_aabb(origin, dir, b.position, b.half_extents()) {
                consider(t, n, Some(i));
            }
        }
        best
    }
}

/// Bounce + friction for a body touching immovable geometry along normal `n`.
fn resolve_against_static(body: &mut RigidBody, n: Vector3<f32>) {
    let vn = body.velocity.dot(n);
    if n.y > 0.7 {
        body.on_ground = true;
    }
    if vn >= 0.0 {
        return;
    }
    let e = if vn < -1.0 { body.restitution } else { 0.0 };
    let normal_impulse = -(1.0 + e) * vn;
    body.velocity += n * normal_impulse;
    // Tumble a bit when smacking into walls at speed
    if normal_impulse > 4.0 {
        let vt = body.velocity - n * body.velocity.dot(n);
        body.angular_velocity += n.cross(vt) * 0.15;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_physics_world_gravity() {
        let mut world = FunnyPhysicsWorld::new();
        let body = RigidBody::new_box(Vector3::new(0.0, 10.0, 0.0), Vector3::new(1.0, 1.0, 1.0), 1.0, None);
        world.bodies.push(body);

        world.step(0.1);
        assert!(world.bodies[0].position.y < 10.0, "Body should fall under gravity");
        assert!(world.bodies[0].velocity.y < 0.0, "Body should have downward velocity");
    }

    #[test]
    fn test_floor_collision_clamp() {
        let mut world = FunnyPhysicsWorld::new();
        world.floor_y = 0.0;
        let mut body = RigidBody::new_box(Vector3::new(0.0, 1.0, 0.0), Vector3::new(0.5, 0.5, 0.5), 1.0, None);
        body.velocity = Vector3::new(0.0, -50.0, 0.0); // High-speed drop
        world.bodies.push(body);

        for _ in 0..10 {
            world.step(0.05);
        }

        assert!(world.bodies[0].position.y >= 0.5, "Body should be clamped above floor");
    }

    #[test]
    fn test_spatial_hash_grid_query() {
        let mut grid = SpatialHashGrid::new(2.0);
        grid.insert(0, Vector3::new(0.5, 0.5, 0.5));
        grid.insert(1, Vector3::new(1.5, 0.5, 0.5));
        grid.insert(2, Vector3::new(20.0, 0.0, 20.0));

        let nearby = grid.query_nearby(Vector3::new(0.5, 0.5, 0.5));
        assert!(nearby.contains(&0));
        assert!(nearby.contains(&1));
        assert!(!nearby.contains(&2), "Distant body should not be in nearby cells");
    }

    #[test]
    fn test_debris_burst_spawning() {
        let mut pool = ParticlePool::new(50);
        pool.spawn_debris_burst(Vector3::new(0.0, 2.0, 0.0), 8);
        assert_eq!(pool.droplets.len(), 8);
        assert!(pool.droplets[0].velocity.y > 0.0, "Debris chunks should burst upward");
    }

    #[test]
    fn test_particle_spray_and_lifetime() {
        let mut pool = ParticlePool::new(100);
        pool.spawn_spray(Vector3::new(0.0, 5.0, 0.0), Vector3::new(1.0, 0.0, 0.0), 5);
        assert_eq!(pool.droplets.len(), 5);

        pool.update(2.0, 0.0);
        assert_eq!(pool.droplets.len(), 0, "Expired particles must be cleaned up");
    }

    #[test]
    fn test_impulse_application() {
        let mut body = RigidBody::new_box(Vector3::new(0.0, 0.0, 0.0), Vector3::new(1.0, 1.0, 1.0), 2.0, None);
        body.apply_impulse(Vector3::new(10.0, 0.0, 0.0));
        assert_eq!(body.velocity.x, 5.0, "Impulse of 10 on mass 2 should give velocity 5");
    }

    #[test]
    fn test_box_lands_on_static_structure() {
        let mut world = FunnyPhysicsWorld::new();
        world.static_colliders.push(StaticBox::new(Vector3::new(0.0, 2.0, 0.0), Vector3::new(3.0, 2.0, 3.0)));
        world.bodies.push(RigidBody::new_box(Vector3::new(0.0, 8.0, 0.0), Vector3::new(0.5, 0.5, 0.5), 1.0, None));
        for _ in 0..240 {
            world.step(1.0 / 60.0);
        }
        let y = world.bodies[0].position.y;
        assert!((y - 4.5).abs() < 0.05, "Crate should rest on top of the 4m building, got y={y}");
    }

    #[test]
    fn test_crates_stack_instead_of_merging() {
        let mut world = FunnyPhysicsWorld::new();
        world.bodies.push(RigidBody::new_box(Vector3::new(0.0, 0.5, 0.0), Vector3::new(0.5, 0.5, 0.5), 2.0, None));
        world.bodies.push(RigidBody::new_box(Vector3::new(0.1, 3.0, 0.0), Vector3::new(0.5, 0.5, 0.5), 2.0, None));
        for _ in 0..240 {
            world.step(1.0 / 60.0);
        }
        let top = world.bodies[1].position.y;
        assert!((top - 1.5).abs() < 0.08, "Top crate should rest on the bottom crate, got y={top}");
    }

    #[test]
    fn test_sleeping_body_falls_when_support_removed() {
        let mut world = FunnyPhysicsWorld::new();
        world.static_colliders.push(StaticBox::new(Vector3::new(0.0, 1.0, 0.0), Vector3::new(1.0, 1.0, 1.0)));
        world.bodies.push(RigidBody::new_box(Vector3::new(0.0, 2.5, 0.0), Vector3::new(0.5, 0.5, 0.5), 1.0, None));
        for _ in 0..120 {
            world.step(1.0 / 60.0);
        }
        assert!(world.bodies[0].is_sleeping, "Resting crate should fall asleep");
        world.static_colliders.clear();
        for _ in 0..120 {
            world.step(1.0 / 60.0);
        }
        assert!(world.bodies[0].position.y < 0.6, "Crate should drop to the floor once its table is gone");
    }

    #[test]
    fn test_sliding_stops_the_same_at_any_framerate() {
        let run = |dt: f32| {
            let mut world = FunnyPhysicsWorld::new();
            let mut b = RigidBody::new_box(Vector3::new(0.0, 0.5, 0.0), Vector3::new(0.5, 0.5, 0.5), 1.0, None);
            b.velocity = Vector3::new(6.0, 0.0, 0.0);
            world.bodies.push(b);
            let steps = (2.0 / dt).round() as usize;
            for _ in 0..steps {
                world.step(dt);
            }
            world.bodies[0].position.x
        };
        let slow = run(1.0 / 30.0);
        let fast = run(1.0 / 240.0);
        assert!((slow - fast).abs() < 0.2, "30fps slid {slow}, 240fps slid {fast}");
    }

    #[test]
    fn test_leak_rate_is_framerate_independent() {
        let run = |dt: f32| {
            let mut world = FunnyPhysicsWorld::new();
            let mut b = RigidBody::new_box(Vector3::new(0.0, 5.0, 0.0), Vector3::new(0.3, 0.7, 0.3), 1.0, None);
            b.is_water_bottle = true;
            b.is_leaking = true;
            world.bodies.push(b);
            for _ in 0..((0.5 / dt).round() as usize) {
                world.step(dt);
            }
            world.particles.droplets.len() as i32
        };
        let (a, b) = (run(1.0 / 30.0), run(1.0 / 144.0));
        assert!((a - b).abs() <= 2, "30fps spawned {a} droplets, 144fps spawned {b}");
    }

    #[test]
    fn test_effects_step_does_not_move_bodies() {
        let mut world = FunnyPhysicsWorld::new();
        let mut b = RigidBody::new_box(Vector3::new(0.0, 5.0, 0.0), Vector3::new(0.3, 0.7, 0.3), 1.0, None);
        b.is_water_bottle = true;
        b.is_leaking = true;
        world.bodies.push(b);
        world.step_effects(0.1);
        assert_eq!(world.bodies[0].position.y, 5.0);
        assert!(!world.particles.droplets.is_empty());
    }

    #[test]
    fn test_kinematic_box_pushes_props_sideways() {
        let mut world = FunnyPhysicsWorld::new();
        world.bodies.push(RigidBody::new_box(Vector3::new(0.6, 0.5, 0.0), Vector3::new(0.5, 0.5, 0.5), 2.0, None));
        world.push_with_box(Vector3::new(0.0, 0.9, 0.0), Vector3::new(0.38, 0.9, 0.38), Vector3::new(5.0, 0.0, 0.0), None);
        assert!(world.bodies[0].position.x >= 0.88 - 1e-4);
        assert!(world.bodies[0].velocity.x > 0.0);
    }

    #[test]
    fn test_raycast_hits_nearest_body() {
        let mut world = FunnyPhysicsWorld::new();
        world.bodies.push(RigidBody::new_box(Vector3::new(0.0, 1.0, -10.0), Vector3::new(0.5, 0.5, 0.5), 1.0, None));
        world.bodies.push(RigidBody::new_box(Vector3::new(0.0, 1.0, -5.0), Vector3::new(0.5, 0.5, 0.5), 1.0, None));
        let hit = world
            .raycast(Vector3::new(0.0, 1.0, 0.0), Vector3::new(0.0, 0.0, -1.0), 50.0, None)
            .expect("should hit");
        assert_eq!(hit.body, Some(1));
        assert!((hit.distance - 4.5).abs() < 1e-4);
        assert_eq!(hit.normal, Vector3::new(0.0, 0.0, 1.0));
    }
}
