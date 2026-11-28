use cgmath::*;

#[derive(Debug, Clone, Copy)]
pub struct Aabb {
    pub min: Point3<f32>,
    pub max: Point3<f32>,
}

impl Aabb {
    pub fn from_center_extents(center: Vector3<f32>, half_extents: Vector3<f32>) -> Self {
        Self {
            min: Point3::new(
                center.x - half_extents.x.abs(),
                center.y - half_extents.y.abs(),
                center.z - half_extents.z.abs(),
            ),
            max: Point3::new(
                center.x + half_extents.x.abs(),
                center.y + half_extents.y.abs(),
                center.z + half_extents.z.abs(),
            ),
        }
    }

    pub fn intersects_aabb(&self, other: &Aabb) -> bool {
        self.min.x <= other.max.x
            && self.max.x >= other.min.x
            && self.min.y <= other.max.y
            && self.max.y >= other.min.y
            && self.min.z <= other.max.z
            && self.max.z >= other.min.z
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Plane {
    pub normal: Vector3<f32>,
    pub distance: f32,
}

impl Plane {
    pub fn from_vec4(v: Vector4<f32>) -> Self {
        let len = Vector3::new(v.x, v.y, v.z).magnitude();
        if len > 1e-6 {
            Self {
                normal: Vector3::new(v.x / len, v.y / len, v.z / len),
                distance: v.w / len,
            }
        } else {
            Self {
                normal: Vector3::unit_y(),
                distance: 0.0,
            }
        }
    }

    pub fn signed_distance(&self, p: Point3<f32>) -> f32 {
        self.normal.dot(Vector3::new(p.x, p.y, p.z)) + self.distance
    }
}

#[derive(Debug, Clone)]
pub struct Frustum {
    pub planes: [Plane; 6],
}

impl Frustum {
    /// Extracts 6 normalized frustum planes from a column-major view-projection matrix.
    pub fn from_view_proj(m: Matrix4<f32>) -> Self {
        let row0 = Vector4::new(m.x.x, m.y.x, m.z.x, m.w.x);
        let row1 = Vector4::new(m.x.y, m.y.y, m.z.y, m.w.y);
        let row2 = Vector4::new(m.x.z, m.y.z, m.z.z, m.w.z);
        let row3 = Vector4::new(m.x.w, m.y.w, m.z.w, m.w.w);

        Self {
            planes: [
                Plane::from_vec4(row3 + row0), // Left
                Plane::from_vec4(row3 - row0), // Right
                Plane::from_vec4(row3 + row1), // Bottom
                Plane::from_vec4(row3 - row1), // Top
                Plane::from_vec4(row2),        // Near (WGPU 0..1 depth)
                Plane::from_vec4(row3 - row2), // Far
            ],
        }
    }

    /// Returns true if the AABB is at least partially inside the frustum.
    pub fn intersects_aabb(&self, aabb: &Aabb) -> bool {
        for plane in &self.planes {
            let p_vertex = Point3::new(
                if plane.normal.x >= 0.0 { aabb.max.x } else { aabb.min.x },
                if plane.normal.y >= 0.0 { aabb.max.y } else { aabb.min.y },
                if plane.normal.z >= 0.0 { aabb.max.z } else { aabb.min.z },
            );
            if plane.signed_distance(p_vertex) < 0.0 {
                return false;
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_aabb_intersection() {
        let a = Aabb::from_center_extents(Vector3::new(0.0, 0.0, 0.0), Vector3::new(1.0, 1.0, 1.0));
        let b = Aabb::from_center_extents(Vector3::new(1.5, 0.0, 0.0), Vector3::new(1.0, 1.0, 1.0));
        let c = Aabb::from_center_extents(Vector3::new(5.0, 0.0, 0.0), Vector3::new(1.0, 1.0, 1.0));

        assert!(a.intersects_aabb(&b));
        assert!(!a.intersects_aabb(&c));
    }

    #[test]
    fn test_frustum_culling_visible_and_culled() {
        let proj = perspective(Deg(60.0), 16.0 / 9.0, 0.1, 100.0);
        let view = Matrix4::look_at_rh(
            Point3::new(0.0, 0.0, 10.0),
            Point3::new(0.0, 0.0, 0.0),
            Vector3::unit_y(),
        );
        let frustum = Frustum::from_view_proj(proj * view);

        let in_front = Aabb::from_center_extents(Vector3::new(0.0, 0.0, 0.0), Vector3::new(1.0, 1.0, 1.0));
        let behind_cam = Aabb::from_center_extents(Vector3::new(0.0, 0.0, 25.0), Vector3::new(1.0, 1.0, 1.0));

        assert!(frustum.intersects_aabb(&in_front), "Origin should be visible");
        assert!(!frustum.intersects_aabb(&behind_cam), "Box behind camera should be culled");
    }
}
