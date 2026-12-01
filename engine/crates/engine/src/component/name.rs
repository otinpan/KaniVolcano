use super::Component;

pub struct NameComponent {
    pub value: String,
}

impl NameComponent {
    pub fn new(name: &str) -> Self {
        Self {
            value: name.to_string(),
        }
    }
}

impl Component for NameComponent {}
