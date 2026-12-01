use super::Component;
use cgmath::{Matrix4, Quaternion, Vector3, vec3};

#[derive(Clone, Debug)]
pub struct NodeTransform {
    pub translation: Vector3<f32>,
    /// Unit quaternion representing the local rotation.
    pub rotation: Quaternion<f32>,
    pub scale: Vector3<f32>,
}

impl NodeTransform {
    pub fn matrix(&self) -> Matrix4<f32> {
        Matrix4::from_translation(self.translation)
            * Matrix4::from(self.rotation)
            * Matrix4::from_nonuniform_scale(self.scale.x, self.scale.y, self.scale.z)
    }
}

impl Default for NodeTransform {
    fn default() -> Self {
        Self {
            translation: vec3(0.0, 0.0, 0.0),
            rotation: Quaternion::new(1.0, 0.0, 0.0, 0.0),
            scale: vec3(1.0, 1.0, 1.0),
        }
    }
}

impl Component for NodeTransform {}
