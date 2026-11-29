use cgmath::*;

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
            self.velocity += impulse / self.mass;
            self.angular_velocity += Vector3::new(
                impulse.z * 0.1,
                impulse.x * 0.1,
                impulse.y * 0.1,
            );
        }
    }
}

// Distance constraint for Rubikon-style Ragdoll joints
#[derive(Debug, Clone)]
pub struct JointConstraint {
    pub body_a: usize,
    pub body_b: usize,
    pub target_dist: f32,
    pub stiffness: f32,
}

#[derive(Debug, Clone)]
pub struct Ragdoll {
    pub name: String,
    pub body_indices: Vec<usize>, // Head, Torso, LeftArm, RightArm, LeftLeg, RightLeg
    pub joints: Vec<JointConstraint>,
}

pub struct RubikonPhysicsWorld {
    pub bodies: Vec<RigidBody>,
    pub ragdolls: Vec<Ragdoll>,
    pub gravity: Vector3<f32>,
    pub floor_y: f32,
    pub enabled: bool,
}

impl RubikonPhysicsWorld {
    pub fn new() -> Self {
        Self {
            bodies: Vec::new(),
            ragdolls: Vec::new(),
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
        // 3 causes ragdolls to clip through the floor; 5 tanks frame times.
        // Hey networking dev: sync liquid_level & is_leaking so remote players see puddles too!
        let sub_steps = 4;
        let sub_dt = (dt.min(0.05)) / sub_steps as f32;

        for _ in 0..sub_steps {
            // 1. Integrate forces and velocities
            for body in self.bodies.iter_mut() {
                if body.mass <= 0.0 {
                    continue;
                }

                // Gravity
                body.velocity += self.gravity * sub_dt;
                // Linear & angular damping
                body.velocity *= (1.0 - 0.25 * sub_dt).clamp(0.0, 1.0);
                body.angular_velocity *= (1.0 - 0.45 * sub_dt).clamp(0.0, 1.0);

                // Position integration
                body.position += body.velocity * sub_dt;
                body.rotation += body.angular_velocity * sub_dt * 57.2958; // to deg

                // Liquid leaking simulation
                if body.is_leaking && body.liquid_level > 0.0 {
                    body.liquid_level = (body.liquid_level - 0.25 * sub_dt).max(0.0);
                }

                // Floor collision (Plane at y = floor_y)
                let half_y = match body.collider {
                    ColliderType::Box { half_extents } => half_extents.y,
                    ColliderType::Sphere { radius } => radius,
                    _ => 0.5,
                };

                if body.position.y - half_y < self.floor_y {
                    body.position.y = self.floor_y + half_y;
                    if body.velocity.y < 0.0 {
                        body.velocity.y = -body.velocity.y * body.restitution;
                        // Surface friction
                        body.velocity.x *= (1.0 - body.friction * 4.0 * sub_dt).clamp(0.0, 1.0);
                        body.velocity.z *= (1.0 - body.friction * 4.0 * sub_dt).clamp(0.0, 1.0);
                    }
                }

                // Friendly playground boundaries (GM Construct cozy bounds)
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
                        }
                        if mass_b > 0.0 {
                            self.bodies[joint.body_b].position -= correction;
                            self.bodies[joint.body_b].velocity -= correction / sub_dt * 0.2;
                        }
                    }
                }
            }

            // 3. Simple Box-Box & Body-Body Repulsion Collision Solver
            let body_count = self.bodies.len();
            for i in 0..body_count {
                for j in (i + 1)..body_count {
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
                        } else if mass_b > 0.0 {
                            self.bodies[j].position += normal * penetration;
                            self.bodies[j].velocity = -self.bodies[j].velocity * 0.3;
                        }
                    }
                }
            }
        }
    }
}

/// Returns the distance `t >= 0.0` along `ray_dir` (normalized) if the ray hits the sphere.
pub fn ray_sphere_intersect(
    ray_origin: Vector3<f32>,
    ray_dir: Vector3<f32>,
    sphere_center: Vector3<f32>,
    sphere_radius: f32,
) -> Option<f32> {
    let oc = ray_origin - sphere_center;
    let b = oc.dot(ray_dir);
    let c = oc.dot(oc) - sphere_radius * sphere_radius;
    let discriminant = b * b - c;
    if discriminant < 0.0 {
        return None;
    }
    let sqrt_d = discriminant.sqrt();
    let t1 = -b - sqrt_d;
    if t1 >= 0.0 {
        return Some(t1);
    }
    let t2 = -b + sqrt_d;
    if t2 >= 0.0 {
        return Some(t2);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_ray_sphere_intersect() {
        let origin = Vector3::new(0.0, 0.0, -5.0);
        let dir = Vector3::new(0.0, 0.0, 1.0);
        let hit = ray_sphere_intersect(origin, dir, Vector3::new(0.0, 0.0, 0.0), 1.0);
        assert_eq!(hit, Some(4.0));

        let miss = ray_sphere_intersect(origin, Vector3::new(0.0, 1.0, 0.0), Vector3::new(0.0, 0.0, 0.0), 1.0);
        assert_eq!(miss, None);
    }
}
