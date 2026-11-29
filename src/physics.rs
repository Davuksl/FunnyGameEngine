use cgmath::*;
use std::collections::HashMap;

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

    pub fn insert(&mut self, body_idx: usize, pos: Vector3<f32>) {
        let key = self.cell_coords(pos);
        self.cells.entry(key).or_default().push(body_idx);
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
}

#[derive(Debug, Clone, PartialEq)]
pub enum ColliderType {
    Box { half_extents: Vector3<f32> },
    Sphere { radius: f32 },
    Plane { normal: Vector3<f32>, distance: f32 },
}

#[derive(Debug, Clone)]
pub struct RigidBody {
    pub position: Vector3<f32>,
    pub velocity: Vector3<f32>,
    pub rotation: Vector3<f32>, // Euler angles
    pub angular_velocity: Vector3<f32>,
    pub mass: f32, // 0.0 = static/immovable
    pub restitution: f32, // bounciness (0.0 to 1.0)
    pub friction: f32,
    pub collider: ColliderType,
    pub is_sleeping: bool,
    pub sleep_timer: f32, // Accumulated time near zero motion
    pub ccd_enabled: bool, // Continuous Collision Detection
    pub entity_index: Option<usize>, // maps back to Entity
    pub is_destructible: bool,
    pub health: f32,
    pub is_water_bottle: bool,
    pub liquid_level: f32, // 0.0 to 1.0
    pub is_leaking: bool,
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
            restitution: 0.35,
            friction: 0.8,
            collider: ColliderType::Box { half_extents },
            is_sleeping: false,
            sleep_timer: 0.0,
            ccd_enabled: true,
            entity_index,
            is_destructible: false,
            health: 100.0,
            is_water_bottle: false,
            liquid_level: 0.85,
            is_leaking: false,
        }
    }

    pub fn new_static_box(
        position: Vector3<f32>,
        half_extents: Vector3<f32>,
        entity_index: Option<usize>,
    ) -> Self {
        Self::new_box(position, half_extents, 0.0, entity_index)
    }

    pub fn apply_impulse(&mut self, impulse: Vector3<f32>) {
        if self.mass > 0.0 {
            // Wake up if asleep
            self.is_sleeping = false;
            self.sleep_timer = 0.0;

            self.velocity += impulse / self.mass;
            self.angular_velocity += Vector3::new(
                impulse.z * 0.1,
                impulse.x * 0.1,
                impulse.y * 0.1,
            );
        }
    }
}

// Distance constraint for articulated Ragdoll joints with angular damping springs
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
    pub body_indices: Vec<usize>, // Head, Torso, LeftArm, RightArm, LeftLeg, RightLeg
    pub joints: Vec<JointConstraint>,
}

#[derive(Debug, Clone)]
pub struct LiquidDroplet {
    pub position: Vector3<f32>,
    pub velocity: Vector3<f32>,
    pub life: f32, // Remaining lifetime in seconds
    pub max_life: f32,
    pub radius: f32,
}

#[derive(Debug, Clone)]
pub struct ParticlePool {
    pub droplets: Vec<LiquidDroplet>,
    pub max_particles: usize,
}

impl ParticlePool {
    pub fn new(max_particles: usize) -> Self {
        Self {
            droplets: Vec::with_capacity(max_particles),
            max_particles,
        }
    }

    pub fn spawn_debris_burst(&mut self, origin: Vector3<f32>, count: usize) {
        use cgmath::InnerSpace;
        for i in 0..count {
            if self.droplets.len() >= self.max_particles {
                break;
            }
            let angle = (i as f32) * (std::f32::consts::PI * 2.0 / count as f32);
            let dir = Vector3::new(angle.cos(), 1.2, angle.sin()).normalize();
            let vel = dir * (4.5 + (i as f32 % 4.0) * 1.2);

            self.droplets.push(LiquidDroplet {
                position: origin + Vector3::new(angle.cos() * 0.2, 0.2, angle.sin() * 0.2),
                velocity: vel,
                life: 2.2,
                max_life: 2.2,
                radius: 0.12, // Larger splinter chunk
            });
        }
    }

    pub fn spawn_spray(&mut self, origin: Vector3<f32>, initial_dir: Vector3<f32>, count: usize) {
        use cgmath::InnerSpace;
        for i in 0..count {
            if self.droplets.len() >= self.max_particles {
                break;
            }
            let spread_x = (i as f32 * 13.37).sin() * 0.4;
            let spread_z = (i as f32 * 27.19).cos() * 0.4;
            let vel = (initial_dir + Vector3::new(spread_x, 0.5, spread_z)).normalize() * (3.0 + (i as f32 % 3.0) * 1.5);

            self.droplets.push(LiquidDroplet {
                position: origin,
                velocity: vel,
                life: 1.8,
                max_life: 1.8,
                radius: 0.08,
            });
        }
    }

    pub fn update(&mut self, dt: f32, floor_y: f32) {
        let gravity = Vector3::new(0.0, -14.0, 0.0);
        let mut i = 0;
        while i < self.droplets.len() {
            self.droplets[i].life -= dt;
            if self.droplets[i].life <= 0.0 {
                self.droplets.swap_remove(i);
                continue;
            }

            self.droplets[i].velocity += gravity * dt;
            let vel = self.droplets[i].velocity;
            self.droplets[i].position += vel * dt;

            // Floor bounce & friction
            if self.droplets[i].position.y < floor_y + self.droplets[i].radius {
                self.droplets[i].position.y = floor_y + self.droplets[i].radius;
                self.droplets[i].velocity.y = -self.droplets[i].velocity.y * 0.25;
                self.droplets[i].velocity.x *= 0.7;
                self.droplets[i].velocity.z *= 0.7;
            }
            i += 1;
        }
    }
}

pub struct FunnyPhysicsWorld {
    pub bodies: Vec<RigidBody>,
    pub ragdolls: Vec<Ragdoll>,
    pub particles: ParticlePool,
    pub spatial_grid: SpatialHashGrid,
    pub gravity: Vector3<f32>,
    pub floor_y: f32,
    pub enabled: bool,
}

impl FunnyPhysicsWorld {
    pub fn new() -> Self {
        Self {
            bodies: Vec::new(),
            ragdolls: Vec::new(),
            particles: ParticlePool::new(1024),
            spatial_grid: SpatialHashGrid::new(2.0),
            gravity: Vector3::new(0.0, -18.0, 0.0),
            floor_y: 0.0,
            enabled: true,
        }
    }

    pub fn step(&mut self, dt: f32) {
        if !self.enabled || dt <= 0.0 {
            return;
        }

        // WARNING: Do not touch sub_steps = 4. 
        // 3 causes ragdolls to achieve quantum tunneling into the backrooms.
        // 5 causes frametime to look like a mountain range on a CRT monitor.
        // 4 is the sacred number handed down by ancient engine engineers.
        // Update active liquid spray particles
        self.particles.update(dt, self.floor_y);

        // Spawn particles from leaking bottles
        let leaking_sources: Vec<(Vector3<f32>, Vector3<f32>)> = self.bodies.iter()
            .filter(|b| b.is_water_bottle && b.is_leaking && b.liquid_level > 0.0)
            .map(|b| (b.position, Vector3::new(0.0, -1.0, 0.0)))
            .collect();

        for (pos, dir) in leaking_sources {
            self.particles.spawn_spray(pos, dir, 2);
        }
        // 4 is the sacred number handed down by ancient engine engineers.
        let sub_steps = 4;
        let sub_dt = (dt.min(0.05)) / sub_steps as f32;

        for _ in 0..sub_steps {
            // 1. Integrate forces and velocities
            for body in self.bodies.iter_mut() {
                if body.mass <= 0.0 {
                    continue;
                }

                // Sleep stabilization check: if velocity is negligible for 0.4s, put body to sleep to conserve CPU
                let speed_sq = body.velocity.magnitude2();
                let ang_speed_sq = body.angular_velocity.magnitude2();
                if speed_sq < 0.03 && ang_speed_sq < 0.03 {
                    body.sleep_timer += sub_dt;
                    if body.sleep_timer > 0.4 {
                        body.is_sleeping = true;
                        body.velocity = Vector3::new(0.0, 0.0, 0.0);
                        body.angular_velocity = Vector3::new(0.0, 0.0, 0.0);
                        continue;
                    }
                } else {
                    body.is_sleeping = false;
                    body.sleep_timer = 0.0;
                }

                if body.is_sleeping {
                    continue;
                }

                // Gravity
                body.velocity += self.gravity * sub_dt;
                // Linear & angular damping - essentially "air viscosity made up by a sleepy developer at 3 AM"
                body.velocity *= (1.0 - 0.25 * sub_dt).clamp(0.0, 1.0);
                body.angular_velocity *= (1.0 - 0.45 * sub_dt).clamp(0.0, 1.0);

                // Continuous Collision Detection (CCD) Raycast Sweep against floor
                let half_y = match body.collider {
                    ColliderType::Box { half_extents } => half_extents.y,
                    ColliderType::Sphere { radius } => radius,
                    _ => 0.5,
                };

                let next_y = body.position.y + body.velocity.y * sub_dt;
                if body.ccd_enabled && (next_y - half_y < self.floor_y) && body.position.y - half_y >= self.floor_y {
                    // Fast projectile floor impact clamp
                    body.position.y = self.floor_y + half_y;
                    body.velocity.y = -body.velocity.y * body.restitution;
                } else {
                    body.position += body.velocity * sub_dt;
                }

                body.rotation += body.angular_velocity * sub_dt * 57.2958; // to deg

                // Liquid leaking simulation
                // Hey networking dev: please serialize liquid_level so clients don't see dry bottles leaking ghost puddles!
                if body.is_leaking && body.liquid_level > 0.0 {
                    body.liquid_level = (body.liquid_level - 0.25 * sub_dt).max(0.0);
                }

                // Floor collision plane clamp
                if body.position.y - half_y < self.floor_y {
                    body.position.y = self.floor_y + half_y;
                    if body.velocity.y < 0.0 {
                        body.velocity.y = -body.velocity.y * body.restitution;
                        // Surface friction
                        body.velocity.x *= (1.0 - body.friction * 4.0 * sub_dt).clamp(0.0, 1.0);
                        body.velocity.z *= (1.0 - body.friction * 4.0 * sub_dt).clamp(0.0, 1.0);
                    }
                }

                // Friendly playground boundaries (Cozy bounds)
                let bound = 28.0;
                if body.position.x > bound {
                    body.position.x = bound;
                    body.velocity.x = -body.velocity.x * body.restitution;
                } else if body.position.x < -bound {
                    body.position.x = -bound;
                    body.velocity.x = -body.velocity.x * body.restitution;
                }
                if body.position.z > bound {
                    body.position.z = bound;
                    body.velocity.z = -body.velocity.z * body.restitution;
                } else if body.position.z < -bound {
                    body.position.z = -bound;
                    body.velocity.z = -body.velocity.z * body.restitution;
                }
            }

            // 2. Solve Ragdoll Joint Constraints (relaxation solver)
            for ragdoll in &self.ragdolls {
                for joint in &ragdoll.joints {
                    if joint.body_a >= self.bodies.len() || joint.body_b >= self.bodies.len() {
                        continue;
                    }
                    let pos_a = self.bodies[joint.body_a].position;
                    let pos_b = self.bodies[joint.body_b].position;

                    let delta = pos_b - pos_a;
                    let dist = delta.magnitude();
                    if dist > 0.0001 {
                        let diff = (dist - joint.target_dist) / dist;
                        let correction = delta * diff * 0.5 * joint.stiffness;

                        let mass_a = self.bodies[joint.body_a].mass;
                        let mass_b = self.bodies[joint.body_b].mass;

                        if mass_a > 0.0 {
                            self.bodies[joint.body_a].position += correction;
                            self.bodies[joint.body_a].velocity += correction / sub_dt * 0.2;
                            self.bodies[joint.body_a].is_sleeping = false;
                        }
                        if mass_b > 0.0 {
                            self.bodies[joint.body_b].position -= correction;
                            self.bodies[joint.body_b].velocity -= correction / sub_dt * 0.2;
                            self.bodies[joint.body_b].is_sleeping = false;
                        }
                    }
                }
            }

            // 3. Broad-phase SpatialHashGrid + Narrow-phase Repulsion Collision Solver
            self.spatial_grid.clear();
            let body_count = self.bodies.len();
            for i in 0..body_count {
                self.spatial_grid.insert(i, self.bodies[i].position);
            }

            for i in 0..body_count {
                let nearby = self.spatial_grid.query_nearby(self.bodies[i].position);
                for j in nearby {
                    if j <= i {
                        continue;
                    }
                    let pos_a = self.bodies[i].position;
                    let pos_b = self.bodies[j].position;
                    let delta = pos_b - pos_a;
                    let dist_sq = delta.magnitude2();

                    // Approximation radius
                    let r_a = 0.8f32;
                    let r_b = 0.8f32;
                    let min_dist = r_a + r_b;

                    if dist_sq < min_dist * min_dist && dist_sq > 0.00001 {
                        let dist = dist_sq.sqrt();
                        let normal = delta / dist;
                        let penetration = min_dist - dist;

                        let mass_a = self.bodies[i].mass;
                        let mass_b = self.bodies[j].mass;

                        if mass_a > 0.0 && mass_b > 0.0 {
                            self.bodies[i].position -= normal * (penetration * 0.5);
                            self.bodies[j].position += normal * (penetration * 0.5);

                            self.bodies[i].is_sleeping = false;
                            self.bodies[j].is_sleeping = false;

                            let relative_velocity = self.bodies[j].velocity - self.bodies[i].velocity;
                            let vel_along_normal = relative_velocity.dot(normal);

                            if vel_along_normal < 0.0 {
                                let impulse_mag = -(1.0 + 0.3) * vel_along_normal / 2.0;
                                let impulse = normal * impulse_mag;
                                self.bodies[i].velocity -= impulse;
                                self.bodies[j].velocity += impulse;
                            }
                        } else if mass_a > 0.0 {
                            self.bodies[i].position -= normal * penetration;
                            self.bodies[i].velocity = -self.bodies[i].velocity * 0.3;
                            self.bodies[i].is_sleeping = false;
                        } else if mass_b > 0.0 {
                            self.bodies[j].position += normal * penetration;
                            self.bodies[j].velocity = -self.bodies[j].velocity * 0.3;
                            self.bodies[j].is_sleeping = false;
                        }
                    }
                }
            }
        }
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

        // Update past lifetime
        pool.update(2.0, 0.0);
        assert_eq!(pool.droplets.len(), 0, "Expired particles must be cleaned up");
    }

    #[test]
    fn test_impulse_application() {
        let mut body = RigidBody::new_box(Vector3::new(0.0, 0.0, 0.0), Vector3::new(1.0, 1.0, 1.0), 2.0, None);
        body.apply_impulse(Vector3::new(10.0, 0.0, 0.0));
        assert_eq!(body.velocity.x, 5.0, "Impulse of 10 on mass 2 should give velocity 5");
    }
}
