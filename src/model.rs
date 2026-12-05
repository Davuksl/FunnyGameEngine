use cgmath::*;

#[repr(C)]
#[derive(Copy, Clone, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Vertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub tex_coords: [f32; 2],
}

impl Vertex {
    const ATTRIBS: [wgpu::VertexAttribute; 3] =
        wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x2];

    pub fn desc() -> wgpu::VertexBufferLayout<'static> {
        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<Vertex>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &Self::ATTRIBS,
        }
    }
}

pub struct Mesh {
    pub vertex_buffer: wgpu::Buffer,
    pub index_buffer: wgpu::Buffer,
    pub num_elements: u32,
}

impl Mesh {
    pub fn new_cube(device: &wgpu::Device) -> Self {
        use wgpu::util::DeviceExt;

        let vertices: &[Vertex] = &[
            // Front face (+Z)
            Vertex { position: [-1.0, -1.0,  1.0], normal: [ 0.0,  0.0,  1.0], tex_coords: [0.0, 0.0] },
            Vertex { position: [ 1.0, -1.0,  1.0], normal: [ 0.0,  0.0,  1.0], tex_coords: [1.0, 0.0] },
            Vertex { position: [ 1.0,  1.0,  1.0], normal: [ 0.0,  0.0,  1.0], tex_coords: [1.0, 1.0] },
            Vertex { position: [-1.0,  1.0,  1.0], normal: [ 0.0,  0.0,  1.0], tex_coords: [0.0, 1.0] },
            // Back face (-Z)
            Vertex { position: [ 1.0, -1.0, -1.0], normal: [ 0.0,  0.0, -1.0], tex_coords: [0.0, 0.0] },
            Vertex { position: [-1.0, -1.0, -1.0], normal: [ 0.0,  0.0, -1.0], tex_coords: [1.0, 0.0] },
            Vertex { position: [-1.0,  1.0, -1.0], normal: [ 0.0,  0.0, -1.0], tex_coords: [1.0, 1.0] },
            Vertex { position: [ 1.0,  1.0, -1.0], normal: [ 0.0,  0.0, -1.0], tex_coords: [0.0, 1.0] },
            // Top face (+Y)
            Vertex { position: [-1.0,  1.0,  1.0], normal: [ 0.0,  1.0,  0.0], tex_coords: [0.0, 0.0] },
            Vertex { position: [ 1.0,  1.0,  1.0], normal: [ 0.0,  1.0,  0.0], tex_coords: [1.0, 0.0] },
            Vertex { position: [ 1.0,  1.0, -1.0], normal: [ 0.0,  1.0,  0.0], tex_coords: [1.0, 1.0] },
            Vertex { position: [-1.0,  1.0, -1.0], normal: [ 0.0,  1.0,  0.0], tex_coords: [0.0, 1.0] },
            // Bottom face (-Y)
            Vertex { position: [-1.0, -1.0, -1.0], normal: [ 0.0, -1.0,  0.0], tex_coords: [0.0, 0.0] },
            Vertex { position: [ 1.0, -1.0, -1.0], normal: [ 0.0, -1.0,  0.0], tex_coords: [1.0, 0.0] },
            Vertex { position: [ 1.0, -1.0,  1.0], normal: [ 0.0, -1.0,  0.0], tex_coords: [1.0, 1.0] },
            Vertex { position: [-1.0, -1.0,  1.0], normal: [ 0.0, -1.0,  0.0], tex_coords: [0.0, 1.0] },
            // Right face (+X)
            Vertex { position: [ 1.0, -1.0,  1.0], normal: [ 1.0,  0.0,  0.0], tex_coords: [0.0, 0.0] },
            Vertex { position: [ 1.0, -1.0, -1.0], normal: [ 1.0,  0.0,  0.0], tex_coords: [1.0, 0.0] },
            Vertex { position: [ 1.0,  1.0, -1.0], normal: [ 1.0,  0.0,  0.0], tex_coords: [1.0, 1.0] },
            Vertex { position: [ 1.0,  1.0,  1.0], normal: [ 1.0,  0.0,  0.0], tex_coords: [0.0, 1.0] },
            // Left face (-X)
            Vertex { position: [-1.0, -1.0, -1.0], normal: [-1.0,  0.0,  0.0], tex_coords: [0.0, 0.0] },
            Vertex { position: [-1.0, -1.0,  1.0], normal: [-1.0,  0.0,  0.0], tex_coords: [1.0, 0.0] },
            Vertex { position: [-1.0,  1.0,  1.0], normal: [-1.0,  0.0,  0.0], tex_coords: [1.0, 1.0] },
            Vertex { position: [-1.0,  1.0, -1.0], normal: [-1.0,  0.0,  0.0], tex_coords: [0.0, 1.0] },
        ];

        let indices: &[u16] = &[
            0,  1,  2,   2,  3,  0,  // Front
            4,  5,  6,   6,  7,  4,  // Back
            8,  9, 10,  10, 11,  8,  // Top
            12, 13, 14,  14, 15, 12,  // Bottom
            16, 17, 18,  18, 19, 16,  // Right
            20, 21, 22,  22, 23, 20,  // Left
        ];

        let vertex_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Cube Vertex Buffer"),
            contents: bytemuck::cast_slice(vertices),
            usage: wgpu::BufferUsages::VERTEX,
        });

        let index_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Cube Index Buffer"),
            contents: bytemuck::cast_slice(indices),
            usage: wgpu::BufferUsages::INDEX,
        });

        Self {
            vertex_buffer,
            index_buffer,
            num_elements: indices.len() as u32,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum EntityType {
    Standard,
    DestructibleCrate,
    WaterBottle,
    WaterPlane,
    RagdollBone,
    Structure,
}

static NEXT_ENTITY_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

fn next_entity_id() -> u64 {
    NEXT_ENTITY_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

#[derive(Debug, Clone, PartialEq)]
pub struct Entity {
    /// Stable identity that survives the entity list being reordered.
    pub id: u64,
    pub name: String,
    pub position: Vector3<f32>,
    pub rotation: Vector3<f32>, // Euler angles in degrees
    pub scale: Vector3<f32>,
    pub color: [f32; 4],
    pub entity_type: EntityType,
    pub physics_body_index: Option<usize>,
}

impl Entity {
    pub fn new(name: &str, position: Vector3<f32>, scale: Vector3<f32>, color: [f32; 4]) -> Self {
        Self {
            id: next_entity_id(),
            name: name.to_string(),
            position,
            rotation: Vector3::new(0.0, 0.0, 0.0),
            scale,
            color,
            entity_type: EntityType::Standard,
            physics_body_index: None,
        }
    }

    pub fn new_with_type(
        name: &str,
        position: Vector3<f32>,
        scale: Vector3<f32>,
        color: [f32; 4],
        entity_type: EntityType,
    ) -> Self {
        Self {
            id: next_entity_id(),
            name: name.to_string(),
            position,
            rotation: Vector3::new(0.0, 0.0, 0.0),
            scale,
            color,
            entity_type,
            physics_body_index: None,
        }
    }

    pub fn to_raw(&self) -> InstanceRaw {
        let rotation_quat =
            Quaternion::from_angle_z(Deg(self.rotation.z))
            * Quaternion::from_angle_y(Deg(self.rotation.y))
            * Quaternion::from_angle_x(Deg(self.rotation.x));

        let model = Matrix4::from_translation(self.position)
            * Matrix4::from(rotation_quat)
            * Matrix4::from_nonuniform_scale(self.scale.x, self.scale.y, self.scale.z);

        InstanceRaw {
            model: model.into(),
            color: self.color,
        }
    }
}

#[repr(C)]
#[derive(Copy, Clone, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub struct InstanceRaw {
    pub model: [[f32; 4]; 4],
    pub color: [f32; 4],
}

impl InstanceRaw {
    /// Axis-aligned instance (no rotation) - cheap path for particles.
    pub fn from_position_scale(position: Vector3<f32>, scale: Vector3<f32>, color: [f32; 4]) -> Self {
        let model = Matrix4::from_translation(position)
            * Matrix4::from_nonuniform_scale(scale.x, scale.y, scale.z);
        Self { model: model.into(), color }
    }

    pub fn is_transparent(&self) -> bool {
        self.color[3] < 0.99
    }

    pub fn translation(&self) -> Vector3<f32> {
        Vector3::new(self.model[3][0], self.model[3][1], self.model[3][2])
    }
}

impl InstanceRaw {
    pub fn desc() -> wgpu::VertexBufferLayout<'static> {
        use std::mem;
        wgpu::VertexBufferLayout {
            array_stride: mem::size_of::<InstanceRaw>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &[
                wgpu::VertexAttribute {
                    offset: 0,
                    shader_location: 5,
                    format: wgpu::VertexFormat::Float32x4,
                },
                wgpu::VertexAttribute {
                    offset: mem::size_of::<[f32; 4]>() as wgpu::BufferAddress,
                    shader_location: 6,
                    format: wgpu::VertexFormat::Float32x4,
                },
                wgpu::VertexAttribute {
                    offset: mem::size_of::<[f32; 8]>() as wgpu::BufferAddress,
                    shader_location: 7,
                    format: wgpu::VertexFormat::Float32x4,
                },
                wgpu::VertexAttribute {
                    offset: mem::size_of::<[f32; 12]>() as wgpu::BufferAddress,
                    shader_location: 8,
                    format: wgpu::VertexFormat::Float32x4,
                },
                wgpu::VertexAttribute {
                    offset: mem::size_of::<[f32; 16]>() as wgpu::BufferAddress,
                    shader_location: 9,
                    format: wgpu::VertexFormat::Float32x4,
                },
            ],
        }
    }
}
