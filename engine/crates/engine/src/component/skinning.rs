use super::Component;
use crate::{EntityId, GltfModelAssetId};
use cgmath::Matrix4;

/// Per-instance skin data, attached to the node that uses the skin.
#[derive(Clone, Debug)]
pub struct SkinningComponent {
    pub(crate) model_id: GltfModelAssetId,
    pub(crate) skin_index: usize,
    pub(crate) joints: Vec<EntityId>,
    pub(crate) matrices: Vec<Matrix4<f32>>,
}

impl Component for SkinningComponent {}
