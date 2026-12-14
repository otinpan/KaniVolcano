use super::Component;

pub struct MorphComponent{
    pub(crate) weights: Vec<f32>,
}

impl Component for MorphComponent{}