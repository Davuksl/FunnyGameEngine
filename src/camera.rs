use cgmath::*;
use std::f32::consts::FRAC_PI_2;
use winit::event::*;
use winit::keyboard::{KeyCode, PhysicalKey};

#[rustfmt::skip]
pub const OPENGL_TO_WGPU_MATRIX: cgmath::Matrix4<f32> = cgmath::Matrix4::new(
    1.0, 0.0, 0.0, 0.0,
    0.0, 1.0, 0.0, 0.0,
    0.0, 0.0, 0.5, 0.5,
    0.0, 0.0, 0.0, 1.0,
);

const SAFE_FRAC_PI_2: f32 = FRAC_PI_2 - 0.0001;

#[derive(Debug, Clone)]
pub struct Camera {
    pub position: Point3<f32>,
    pub yaw: Rad<f32>,
    pub pitch: Rad<f32>,
}

impl Camera {
    pub fn new<V: Into<Point3<f32>>, Y: Into<Rad<f32>>, P: Into<Rad<f32>>>(
        position: V,
        yaw: Y,
        pitch: P,
    ) -> Self {
        Self {
            position: position.into(),
            yaw: yaw.into(),
            pitch: pitch.into(),
        }
    }

    pub fn calc_matrix(&self) -> Matrix4<f32> {
        let (sin_pitch, cos_pitch) = self.pitch.0.sin_cos();
        let (sin_yaw, cos_yaw) = self.yaw.0.sin_cos();

        Matrix4::look_to_rh(
            self.position,
            Vector3::new(cos_pitch * cos_yaw, sin_pitch, cos_pitch * sin_yaw).normalize(),
            Vector3::unit_y(),
        )
    }
}

pub struct Projection {
    aspect: f32,
    fovy: Rad<f32>,
    znear: f32,
    zfar: f32,
}

impl Projection {
    pub fn new<F: Into<Rad<f32>>>(width: u32, height: u32, fovy: F, znear: f32, zfar: f32) -> Self {
        Self {
            aspect: width as f32 / height.max(1) as f32,
            fovy: fovy.into(),
            znear,
            zfar,
        }
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        self.aspect = width as f32 / height.max(1) as f32;
    }

    pub fn calc_matrix(&self) -> Matrix4<f32> {
        OPENGL_TO_WGPU_MATRIX * perspective(self.fovy, self.aspect, self.znear, self.zfar)
    }
}

#[repr(C)]
#[derive(Debug, Copy, Clone, bytemuck::Pod, bytemuck::Zeroable)]
pub struct CameraUniform {
    pub view_proj: [[f32; 4]; 4],
    pub view_pos: [f32; 4],
}

impl CameraUniform {
    pub fn new() -> Self {
        use cgmath::SquareMatrix;
        Self {
            view_proj: Matrix4::identity().into(),
            view_pos: [0.0; 4],
        }
    }

    pub fn update_view_proj(&mut self, camera: &Camera, projection: &Projection) {
        self.view_pos = [camera.position.x, camera.position.y, camera.position.z, 1.0];
        self.view_proj = (projection.calc_matrix() * camera.calc_matrix()).into();
    }
}

#[derive(Debug)]
pub struct CameraController {
    pub speed: f32,
    pub sprint_multiplier: f32,
    pub sensitivity: f32,
    pub is_forward_pressed: bool,
    pub is_backward_pressed: bool,
    pub is_left_pressed: bool,
    pub is_right_pressed: bool,
    pub is_up_pressed: bool,
    pub is_down_pressed: bool,
    pub is_sprint_pressed: bool,
    pub rotate_horizontal: f32,
    pub rotate_vertical: f32,
    pub active: bool,
    pub trauma: f32, // Screen shake trauma level (0.0 to 1.0)
    pub trauma_timer: f32,
}

impl CameraController {
    pub fn new(speed: f32, sensitivity: f32) -> Self {
        Self {
            speed,
            sprint_multiplier: 2.5,
            sensitivity,
            is_forward_pressed: false,
            is_backward_pressed: false,
            is_left_pressed: false,
            is_right_pressed: false,
            is_up_pressed: false,
            is_down_pressed: false,
            is_sprint_pressed: false,
            rotate_horizontal: 0.0,
            rotate_vertical: 0.0,
            active: true,
            trauma: 0.0,
            trauma_timer: 0.0,
        }
    }

    pub fn add_trauma(&mut self, amount: f32) {
        self.trauma = (self.trauma + amount).clamp(0.0, 1.0);
    }

    pub fn process_keyboard(&mut self, keycode: PhysicalKey, state: ElementState) -> bool {
        let is_pressed = state == ElementState::Pressed;
        match keycode {
            PhysicalKey::Code(KeyCode::KeyW) | PhysicalKey::Code(KeyCode::ArrowUp) => {
                self.is_forward_pressed = is_pressed;
                true
            }
            PhysicalKey::Code(KeyCode::KeyS) | PhysicalKey::Code(KeyCode::ArrowDown) => {
                self.is_backward_pressed = is_pressed;
                true
            }
            PhysicalKey::Code(KeyCode::KeyA) | PhysicalKey::Code(KeyCode::ArrowLeft) => {
                self.is_left_pressed = is_pressed;
                true
            }
            PhysicalKey::Code(KeyCode::KeyD) | PhysicalKey::Code(KeyCode::ArrowRight) => {
                self.is_right_pressed = is_pressed;
                true
            }
            PhysicalKey::Code(KeyCode::Space) => {
                self.is_up_pressed = is_pressed;
                true
            }
            PhysicalKey::Code(KeyCode::ShiftLeft) | PhysicalKey::Code(KeyCode::ShiftRight) => {
                self.is_sprint_pressed = is_pressed;
                true
            }
            PhysicalKey::Code(KeyCode::KeyC) | PhysicalKey::Code(KeyCode::ControlLeft) => {
                self.is_down_pressed = is_pressed;
                true
            }
            _ => false,
        }
    }

    pub fn process_mouse(&mut self, mouse_dx: f64, mouse_dy: f64) {
        if self.active {
            // Accumulate: several cursor events can arrive within one frame.
            self.rotate_horizontal += mouse_dx as f32;
            self.rotate_vertical += mouse_dy as f32;
        }
    }

    pub fn update_camera(&mut self, camera: &mut Camera, dt: f32) {
        let (yaw_sin, yaw_cos) = camera.yaw.0.sin_cos();
        let forward = Vector3::new(yaw_cos, 0.0, yaw_sin).normalize();
        let right = Vector3::new(-yaw_sin, 0.0, yaw_cos).normalize();

        let mut actual_speed = self.speed;
        if self.is_sprint_pressed {
            actual_speed *= self.sprint_multiplier;
        }

        if self.is_forward_pressed {
            camera.position += forward * actual_speed * dt;
        }
        if self.is_backward_pressed {
            camera.position -= forward * actual_speed * dt;
        }
        if self.is_right_pressed {
            camera.position += right * actual_speed * dt;
        }
        if self.is_left_pressed {
            camera.position -= right * actual_speed * dt;
        }
        if self.is_up_pressed {
            camera.position.y += actual_speed * dt;
        }
        if self.is_down_pressed {
            camera.position.y -= actual_speed * dt;
        }

        // Mouse rotation: pixels -> radians. Not scaled by dt, otherwise look speed
        // changes with framerate (mouse deltas are already "per frame").
        const RADIANS_PER_PIXEL: f32 = 0.006;
        camera.yaw += Rad(self.rotate_horizontal * self.sensitivity * RADIANS_PER_PIXEL);
        camera.pitch += Rad(-self.rotate_vertical * self.sensitivity * RADIANS_PER_PIXEL);

        // Apply procedural trauma screen shake (decaying non-linear shake)
        if self.trauma > 0.001 {
            self.trauma_timer += dt * 35.0;
            let shake = self.trauma * self.trauma;
            let yaw_offset = (self.trauma_timer * 1.3).sin() * 0.015 * shake;
            let pitch_offset = (self.trauma_timer * 1.7).cos() * 0.012 * shake;
            camera.yaw += Rad(yaw_offset);
            camera.pitch += Rad(pitch_offset);
            // Linear trauma decay
            self.trauma = (self.trauma - dt * 0.9).max(0.0);
        }

        self.rotate_horizontal = 0.0;
        self.rotate_vertical = 0.0;

        if camera.pitch < -Rad(SAFE_FRAC_PI_2) {
            camera.pitch = -Rad(SAFE_FRAC_PI_2);
        } else if camera.pitch > Rad(SAFE_FRAC_PI_2) {
            camera.pitch = Rad(SAFE_FRAC_PI_2);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_camera_initialization() {
        let cam = Camera::new((0.0, 5.0, 10.0), Deg(-90.0), Deg(0.0));
        assert_eq!(cam.position.y, 5.0);
        assert_eq!(cam.position.z, 10.0);
    }

    #[test]
    fn test_camera_movement() {
        let mut cam = Camera::new((0.0, 0.0, 0.0), Deg(0.0), Deg(0.0));
        let mut controller = CameraController::new(10.0, 0.5);
        controller.is_forward_pressed = true;
        controller.update_camera(&mut cam, 0.1);

        assert!(cam.position.x > 0.0, "Camera should advance forward along X");
    }
}
