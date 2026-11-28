use cgmath::*;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum RenderMode {
    Normal = 0,
    RtxCuda = 1,
    CyclesBlender = 2,
    AmdFidelityFx = 3,
}

#[repr(C)]
#[derive(Debug, Copy, Clone, bytemuck::Pod, bytemuck::Zeroable)]
pub struct LightUniform {
    pub dir_direction: [f32; 4],
    pub dir_color: [f32; 4],     // rgb + intensity
    pub ambient_color: [f32; 4], // rgb + intensity
    pub point1_pos: [f32; 4],   // xyz + intensity
    pub point1_color: [f32; 4], // rgb + 0
    pub point2_pos: [f32; 4],   // xyz + intensity
    pub point2_color: [f32; 4], // rgb + 0
    pub render_params: [f32; 4], // x = mode, y = time, z = liquid_level, w = unused
}

#[derive(Debug, Clone)]
pub struct LightSettings {
    pub dir_direction: Vector3<f32>,
    pub dir_color: [f32; 3],
    pub dir_intensity: f32,
    pub ambient_color: [f32; 3],
    pub ambient_intensity: f32,
    // Point Light 1
    pub point1_pos: Vector3<f32>,
    pub point1_color: [f32; 3],
    pub point1_intensity: f32,
    // Point Light 2
    pub point2_pos: Vector3<f32>,
    pub point2_color: [f32; 3],
    pub point2_intensity: f32,
    // Dynamic light animation toggle
    pub animate_lights: bool,
    // Render Mode Switcher
    pub render_mode: RenderMode,
    pub time: f32,
}

impl LightSettings {
    pub fn default() -> Self {
        Self {
            dir_direction: Vector3::new(-0.8, -1.2, -0.6).normalize(),
            dir_color: [1.0, 0.98, 0.92], // Warm sunlight
            dir_intensity: 1.4,
            ambient_color: [0.25, 0.35, 0.48], // Friendly blue sky tone
            ambient_intensity: 0.6,
            point1_pos: Vector3::new(4.0, 3.0, 3.0),
            point1_color: [0.1, 0.8, 1.0], // Neon Cyan
            point1_intensity: 3.5,
            point2_pos: Vector3::new(-4.0, 3.0, -3.0),
            point2_color: [1.0, 0.3, 0.6], // Neon Pink
            point2_intensity: 3.5,
            animate_lights: true,
            render_mode: RenderMode::Normal,
            time: 0.0,
        }
    }

    pub fn to_uniform(&self) -> LightUniform {
        LightUniform {
            dir_direction: [self.dir_direction.x, self.dir_direction.y, self.dir_direction.z, 0.0],
            dir_color: [self.dir_color[0], self.dir_color[1], self.dir_color[2], self.dir_intensity],
            ambient_color: [self.ambient_color[0], self.ambient_color[1], self.ambient_color[2], self.ambient_intensity],
            point1_pos: [self.point1_pos.x, self.point1_pos.y, self.point1_pos.z, self.point1_intensity],
            point1_color: [self.point1_color[0], self.point1_color[1], self.point1_color[2], 1.0],
            point2_pos: [self.point2_pos.x, self.point2_pos.y, self.point2_pos.z, self.point2_intensity],
            point2_color: [self.point2_color[0], self.point2_color[1], self.point2_color[2], 1.0],
            render_params: [self.render_mode as u32 as f32, self.time, 1.0, 0.0],
        }
    }

    pub fn update(&mut self, time: f32) {
        self.time = time;
        if self.animate_lights {
            // Orbit point light 1
            self.point1_pos.x = (time * 1.0).cos() * 7.0;
            self.point1_pos.z = (time * 1.0).sin() * 7.0;
            self.point1_pos.y = 2.5 + (time * 2.0).sin() * 1.2;

            // Orbit point light 2 in opposite direction
            self.point2_pos.x = (-time * 0.8).cos() * 8.0;
            self.point2_pos.z = (-time * 0.8).sin() * 8.0;
            self.point2_pos.y = 2.0 + (time * 1.6).cos() * 1.0;
        }
    }
}
