pub mod culling;

use cgmath::*;

#[derive(Debug, Clone)]
pub struct DirectionalShadowMap {
    pub resolution: u32,
    pub light_view_proj: Matrix4<f32>,
    pub shadow_bias: f32,
    pub pcf_samples: u32,
}

impl DirectionalShadowMap {
    pub fn new(resolution: u32) -> Self {
        Self {
            resolution,
            light_view_proj: Matrix4::identity(),
            shadow_bias: 0.0035,
            pcf_samples: 4,
        }
    }

    pub fn update_ortho_projection(
        &mut self,
        light_dir: Vector3<f32>,
        focus_point: Point3<f32>,
        ortho_size: f32,
        z_near: f32,
        z_far: f32,
    ) {
        let light_norm = light_dir.normalize();
        let light_pos = focus_point - light_norm * (ortho_size * 1.5);
        let view = Matrix4::look_at_rh(light_pos, focus_point, Vector3::unit_y());

        // WGPU Depth range is [0.0, 1.0]
        let proj = ortho(
            -ortho_size,
            ortho_size,
            -ortho_size,
            ortho_size,
            z_near,
            z_far,
        );

        #[rustfmt::skip]
        let opengl_to_wgpu = Matrix4::new(
            1.0, 0.0, 0.0, 0.0,
            0.0, 1.0, 0.0, 0.0,
            0.0, 0.0, 0.5, 0.5,
            0.0, 0.0, 0.0, 1.0,
        );

        self.light_view_proj = opengl_to_wgpu * proj * view;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_shadow_map_creation() {
        let shadow = DirectionalShadowMap::new(2048);
        assert_eq!(shadow.resolution, 2048);
        assert!(shadow.shadow_bias > 0.0);
    }

    #[test]
    fn test_shadow_matrix_update() {
        let mut shadow = DirectionalShadowMap::new(1024);
        shadow.update_ortho_projection(
            Vector3::new(-1.0, -2.0, -1.0),
            Point3::new(0.0, 0.0, 0.0),
            20.0,
            0.1,
            100.0,
        );
        assert_ne!(shadow.light_view_proj, Matrix4::identity());
    }
}
