//! Modular playground construction and versioned map layout data.
pub mod layout;
pub mod diff;
pub mod playground;

pub use layout::{MapEntityData, MapLayoutData, MapLayoutError};
pub use playground::{PlaygroundPreset, PropSpawnPreset};
