#![allow(
    dead_code,
    unsafe_op_in_unsafe_fn,
    unused_variables,
    clippy::too_many_arguments,
    clippy::unnecessary_wraps
)]

mod audio;
mod animation_player;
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
mod transform;
mod skinning;
mod morph;
mod light;

pub use audio::AudioSourceComponent;
pub use animation_player::{AnimationPlayerComponent, AnimationSource};
pub(crate) use animation_player::{AnimationPlayback, AnimationTransition};
pub use camera::CameraComponent;
pub use transform::TransformComponent;
pub use material::{Material,AlphaMode};
pub use mesh_renderer::MeshRendererComponent;
pub use name::NameComponent;
pub use pending_primitive_mesh::PendingPrimitiveMeshComponent;
pub use rotator::RotatorComponent;
pub use scene_owned::{SceneId, SceneOwnedComponent};
pub use tags::TagsComponent;
pub use text::{TextComponent,TextPipeline};
pub use visibility::VisibilityComponent;
pub use draw_order::DrawOrderComponent;
pub use gltf_model::GltfModelRootComponent;
pub use parent::ParentComponent;
pub use global_transform::GlobalTransformComponent;
pub use node_transform::NodeTransformComponent;
pub use skinning::SkinningComponent;
pub use morph::MorphComponent;
pub use light::{PointLightComponent, SpotLightComponent, DirectionalLightComponent, AmbientLightComponent};

// Component does not have short reference like &'a str, &String
pub trait Component: 'static {}
