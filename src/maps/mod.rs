//! Modular playground construction and versioned map layout data.
pub mod layout;
pub mod playground;

pub use layout::{MapEntityData, MapLayoutData, MapLayoutError};
pub use playground::{spawn_preset, PlaygroundMap, PlaygroundPreset};
