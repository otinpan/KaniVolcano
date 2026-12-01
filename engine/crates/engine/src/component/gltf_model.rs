use crate::{GltfModelAssetId, EntityId};
use super::{Component};

#[derive(Clone, Debug)]
pub struct GltfModelRoot{
    pub model_id: GltfModelAssetId,
    pub nodes: Vec<Option<EntityId>>,
}

impl GltfModelRoot{
    pub fn new(model_id: GltfModelAssetId, nodes: Vec<Option<EntityId>>) -> Self{
        Self {
            model_id,
            nodes
        }
    }
}

impl Component for GltfModelRoot{}