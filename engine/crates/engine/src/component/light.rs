use super::Component;
use cgmath::{Vector3, vec3};

#[derive(Clone, Copy, Debug)]
pub struct PointLightComponent{
    pub color: Vector3<f32>,
    pub intensity: f32,
    pub range: f32,
}

impl Component for PointLightComponent{}

impl Default for PointLightComponent{
    fn default() -> Self{
        Self{
            color: vec3(1.0, 1.0, 1.0),
            intensity: 1.0,
            range: 10.0
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct SpotLightComponent{
    pub color: Vector3<f32>,
    pub intensity: f32,
    pub range: f32,
    pub inner_angle: f32,
    pub outer_angle: f32,
}

impl Component for SpotLightComponent{}

impl Default for SpotLightComponent{
    fn default() -> Self{
        Self {
            color: vec3(1.0, 1.0, 1.0),
            intensity: 1.0,
            range: 10.0,
            inner_angle: 15.0,
            outer_angle: 25.0,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct DirectionalLightComponent{
    pub color: Vector3<f32>,
    pub intensity: f32,
}

impl Component for DirectionalLightComponent {}

impl Default for DirectionalLightComponent {
    fn default() -> Self {
        Self {
            color: vec3(0.5, 0.5, 0.5),
            intensity: 1.0,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct AmbientLightComponent{
    pub color: Vector3<f32>,
    pub intensity: f32,
}

impl Component for AmbientLightComponent {}

impl Default for AmbientLightComponent {
    fn default() -> Self {
        Self {
            color: vec3(0.1, 0.1, 0.1),
            intensity: 1.0,
        }
    }
}

