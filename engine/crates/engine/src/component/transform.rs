use super::Component;
use kani_volcano_math::Transform;

#[derive(Clone, Debug)]
pub struct TransformComponent {
    pub transform: Transform,
}

impl Component for TransformComponent {}