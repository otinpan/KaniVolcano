#![allow(
    dead_code,
    unsafe_op_in_unsafe_fn,
    unused_variables,
    clippy::too_many_arguments,
    clippy::unnecessary_wraps
)]
use crate::TransformComponent;
use anyhow::Result;
use cgmath::{Vector2, Vector3};

mod camera_system;
mod animation_system;
mod rotator_system;
mod thread_profiler_system;
mod transform_system;
mod skinning_system;

pub use super::render_command::RenderCommandQueue;
pub use super::asset_load_command::AssetLoadCommandQueue;
pub use super::audio_command::AudioCommandQueue;
pub use super::scene_command::SceneCommandQueue;
pub use super::time_management::TimeManagementCommandQueue;
use crate::component::{Material, VisibilityComponent};
use crate::primitive::spawn_primitive_from_mesh;
use crate::{
    EntityId, Input, MeshAssetId, PendingPrimitiveMeshComponent, PrimitiveShape, Resources, Time, World,
};
use kani_volcano_math::Transform;
use renderer_vulkan::PipelineKey;

use crate::{
    AssetApi, EntityApi, InputApi, ObjectApi, RenderCommandApi, SceneCommandApi, TimeApi, AssetLoadApi,
    AudioApi, TimeManagementApi,
};
pub use camera_system::CameraSystem;
pub use animation_system::AnimationSystem;
pub use rotator_system::RotatorSystem;
pub use thread_profiler_system::ThreadProfilerSystem;
pub use transform_system::TransformSystem;
pub use skinning_system::SkinningSystem;

type Vec2 = Vector2<f32>;
type Vec3 = Vector3<f32>;

pub struct UpdateContext<'a> {
    world: &'a mut World,
    input: &'a Input,
    time: &'a Time,
    resources: &'a mut Resources,
    render_commands: &'a mut RenderCommandQueue,
    asset_load_commands: &'a mut AssetLoadCommandQueue,
    audio_commands: &'a mut AudioCommandQueue,
    scene_commands: &'a mut SceneCommandQueue,
    time_management_commands: &'a mut TimeManagementCommandQueue,
}

impl<'a> UpdateContext<'a> {
    pub(crate) fn new(
        world: &'a mut World,
        input: &'a Input,
        time: &'a Time,
        resources: &'a mut Resources,
        render_commands: &'a mut RenderCommandQueue,
        asset_load_commands: &'a mut AssetLoadCommandQueue,
        audio_commands: &'a mut AudioCommandQueue,
        scene_commands: &'a mut SceneCommandQueue,
        time_management_commands: &'a mut TimeManagementCommandQueue,
    ) -> Self {
        Self {
            world,
            input,
            time,
            resources,
            render_commands,
            asset_load_commands,
            audio_commands,
            scene_commands,
            time_management_commands,
        }
    }

    // create new primitive entity and new mesh
    // entity is create here, but mesh is created in RenderSystem using VulkanRenderer.
    // the frame this called do not render new primitive
    pub(crate) fn enqueue_spawn_shape(
        &mut self,
        shape: PrimitiveShape,
        transform: Transform,
        material: Material,
        auto_release: bool,
    ) -> Result<EntityId> {
        let entity = self.spawn();

        if let Err(error) = self.add_component(entity, PendingPrimitiveMeshComponent {
            shape, material, auto_release,
        }) {
            self.world_mut().despawn(entity);
            return Err(error);
        }
        self.add_component(entity, TransformComponent { transform: transform })?;
        self.add_component(entity, VisibilityComponent::default())?;

        self.render_commands.create_primitive_mesh(entity);

        Ok(entity)
    }
}

impl super::api::JobApi for UpdateContext<'_> {}


impl EntityApi for UpdateContext<'_> {
    fn world(&self) -> &World {
        &self.world
    }
    fn world_mut(&mut self) -> &mut World {
        &mut self.world
    }

    fn render_commands(&self) -> &RenderCommandQueue {
        &self.render_commands
    }
    fn render_commands_mut(&mut self) -> &mut RenderCommandQueue {
        &mut self.render_commands
    }

    fn resources(&self) -> &Resources {
        &self.resources
    }
    fn resources_mut(&mut self) -> &mut Resources {
        &mut self.resources
    }
}

impl ObjectApi for UpdateContext<'_> {
    fn spawn_primitive_from_mesh(
        &mut self,
        asset_id: MeshAssetId,
        material: Material,
        transform: Transform,
    ) -> Result<EntityId> {
        spawn_primitive_from_mesh(self.world, self.resources, asset_id, material, transform)
    }

    fn primitive_material(
        &self,
        color: Vec3,
        alpha: f32,
        texture: Option<&str>,
        pipeline_key: PipelineKey,
    ) -> Result<Material> {
        let texture = texture
            .map(|name| self.texture_asset_id(name))
            .transpose()?;

        Ok(Material {
            base_color: color.extend(alpha),
            base_color_texture: texture,
            pipeline_key,
            ..Material::default()
        })
    }

    fn spawn_shape_with_material(
        &mut self,
        shape: PrimitiveShape,
        transform: Transform,
        material: Material,
        auto_release: bool,
    ) -> Result<EntityId> {
        self.enqueue_spawn_shape(shape, transform, material, auto_release)
    }
}

impl AssetApi for UpdateContext<'_> {
    fn resources(&self) -> &Resources {
        &self.resources
    }

    fn resources_mut(&mut self) -> &mut Resources {
        &mut self.resources
    }
}

impl InputApi for UpdateContext<'_> {
    fn input(&self) -> &Input {
        &self.input
    }
}

impl TimeApi for UpdateContext<'_> {
    fn time(&self) -> &Time {
        &self.time
    }
}

impl RenderCommandApi for UpdateContext<'_> {
    fn render_commands_mut(&mut self) -> &mut RenderCommandQueue {
        &mut self.render_commands
    }
}

impl SceneCommandApi for UpdateContext<'_> {
    fn scene_commands_mut(&mut self) -> &mut SceneCommandQueue {
        &mut self.scene_commands
    }
}

impl AssetLoadApi for UpdateContext<'_>{
    fn asset_load_commands_mut(&mut self) -> &mut AssetLoadCommandQueue{
        &mut self.asset_load_commands
    }
}

impl AudioApi for UpdateContext<'_>{
    fn audio_commands_mut(&mut self) -> &mut AudioCommandQueue{
        &mut self.audio_commands
    }
}

impl TimeManagementApi for UpdateContext<'_>{
    fn time_management_commands_mut(&mut self) -> &mut TimeManagementCommandQueue {
        &mut self.time_management_commands
    }
}



pub struct ScheduledUpdateSystem {
    pub name: String,
    pub system: Box<dyn UpdateSystem>,
    pub enabled: bool,
}
pub trait UpdateSystem {
    fn update(&mut self, context: &mut UpdateContext<'_>) -> Result<()>;
}
