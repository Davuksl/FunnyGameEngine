use cgmath::Vector3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EngineRole {
    AntigravityCore,
    OpenCodeNetworkingAudio,
    CodexEditorMapsUi,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum RenderModeType {
    Normal = 0,
    RtxCuda = 1,
    CyclesBlender = 2,
    AmdFidelityFx = 3,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum EntityCategory {
    Standard,
    DestructibleCrate,
    WaterBottle,
    WaterPlane,
    RagdollBone,
    Structure,
    NetworkRemotePlayer,
    AudioEmitter,
}

#[derive(Debug, Clone)]
pub struct TransformData {
    pub position: Vector3<f32>,
    pub rotation: Vector3<f32>, // Euler angles (deg)
    pub scale: Vector3<f32>,
}

impl Default for TransformData {
    fn default() -> Self {
        Self {
            position: Vector3::new(0.0, 0.0, 0.0),
            rotation: Vector3::new(0.0, 0.0, 0.0),
            scale: Vector3::new(1.0, 1.0, 1.0),
        }
    }
}

pub trait SharedComponent: std::fmt::Debug + Send + Sync {
    fn component_name(&self) -> &'static str;
}

pub trait NetworkSyncPacket: Send + Sync {
    fn packet_id(&self) -> u32;
    fn serialize_payload(&self) -> Vec<u8>;
}

pub trait MapGenerator: Send + Sync {
    fn map_name(&self) -> &'static str;
    fn build_dimensions(&self) -> (f32, f32);
}

pub trait EditorPlugin: Send + Sync {
    fn plugin_name(&self) -> &'static str;
    fn is_active(&self) -> bool;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_transform_default() {
        let t = TransformData::default();
        assert_eq!(t.position, Vector3::new(0.0, 0.0, 0.0));
        assert_eq!(t.scale, Vector3::new(1.0, 1.0, 1.0));
    }

    #[test]
    fn test_render_modes() {
        assert_eq!(RenderModeType::Normal as u32, 0);
        assert_eq!(RenderModeType::RtxCuda as u32, 1);
        assert_eq!(RenderModeType::CyclesBlender as u32, 2);
        assert_eq!(RenderModeType::AmdFidelityFx as u32, 3);
    }
}
