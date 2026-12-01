use super::Component;
#[derive(Clone, Copy, Debug, Default)]
pub struct DrawOrderComponent(pub i32);

impl Component for DrawOrderComponent {}