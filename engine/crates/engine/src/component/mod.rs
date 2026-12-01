#![allow(
    dead_code,
    unsafe_op_in_unsafe_fn,
    unused_variables,
    clippy::too_many_arguments,
    clippy::unnecessary_wraps
)]

mod audio;
mod camera;
mod material;
mod mesh_renderer;
mod name;
mod pending_primitive_mesh;
mod rotator;
mod scene_owned;
mod tags;
mod text;
mod draw_order;
mod visibility;
mod gltf_model;
mod parent;
mod global_transform;
mod node_transform;

pub use audio::AudioSource;
pub use camera::Camera;
pub use camera::Camera as CameraComponent;
use kani_volcano_math::Transform;
pub use material::{Material,AlphaMode};
pub use mesh_renderer::MeshRenderer;
pub use name::Name;
pub use pending_primitive_mesh::PendingPrimitiveMesh;
pub use rotator::Rotator;
pub use scene_owned::{SceneId, SceneOwned};
pub use tags::Tags;
pub use text::{Text,TextPipeline};
pub use visibility::Visibility;
pub use draw_order::DrawOrder;
pub use gltf_model::GltfModelRoot;
pub use parent::ParentComponent;
pub use global_transform::GlobalTransform;
pub use node_transform::NodeTransform;

// Component does not have short reference like &'a str, &String
pub trait Component: 'static {}

impl Component for Transform {}
