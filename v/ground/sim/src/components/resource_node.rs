//! Resource node components

use bevy_ecs::prelude::*;
use shared::ResourceType;

/// A resource on the map: a tree, or a stone deposit. Nodes never run out;
/// they decide where lumber camps and mines may be built, and workers there
/// gather beside them.
#[derive(Component, Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct ResourceNode {
    pub resource_type: ResourceType,
}

impl ResourceNode {
    pub fn new(resource_type: ResourceType) -> Self {
        Self { resource_type }
    }
}
