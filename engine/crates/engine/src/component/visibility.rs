use super::Component;
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct VisibilityComponent {
    pub is_visible: bool,
}

impl Default for VisibilityComponent {
    fn default() -> Self {
        Self { is_visible: true }
    }
}

impl Component for VisibilityComponent {}
