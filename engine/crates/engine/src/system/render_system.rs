use crate::TransformComponent;
use std::collections::HashMap;
use crate::{ParentComponent, SkinningComponent, MorphComponent};
use anyhow::{Result, anyhow};
use cgmath::InnerSpace;
use crate::{AmbientLightComponent, DirectionalLightComponent, PointLightComponent, SpotLightComponent};
use renderer_vulkan::{
    RenderAmbientLight, RenderDirectionalLight, RenderPointLight, RenderSpotLight,
    RenderCamera, RenderItem, SkyboxTextureHandle, VulkanRenderer, RenderLights,
    TextRenderItem, Msaa,
};

use super::render_command::{RenderCommand, RenderCommandQueue};
use crate::AssetApi;
use crate::primitive::{PrimitiveMesh, create_primitive_with_layout, update_primitive_mesh};
use crate::{EntityId, MeshAssetId, Resources, World, GlobalTransformComponent, DrawOrderComponent};

use crate::component::{CameraComponent, Component, MeshRendererComponent, PendingPrimitiveMeshComponent, VisibilityComponent};

pub struct RenderContext<'a> {
    world: &'a mut World,
    resources: &'a mut Resources,
    renderer: &'a mut VulkanRenderer,
    render_commands: &'a mut RenderCommandQueue,
}

impl<'a> RenderContext<'a> {
    pub(crate) fn new(
        world: &'a mut World,
        resources: &'a mut Resources,
        renderer: &'a mut VulkanRenderer,
        render_commands: &'a mut RenderCommandQueue,
    ) -> Self {
        Self {
            world,
            resources,
            renderer,
            render_commands,
        }
    }

    pub fn add_component<T: Component>(&mut self, entity: EntityId, component: T) -> Result<()> {
        crate::EntityApi::add_component(self, entity, component)
    }

    pub fn remove_component<T: Component>(&mut self, entity: EntityId) -> bool {
        crate::EntityApi::remove_component::<T>(self, entity)
    }

    pub fn query1<A>(&self) -> Box<dyn Iterator<Item=(EntityId,&A)> + '_>
    where 
        A: Component,
    {
        self.world.query1::<A>()
    }

    pub fn query2<A, B>(&self) -> Box<dyn Iterator<Item = (EntityId, &A, &B)> + '_>
    where
        A: Component,
        B: Component,
    {
        self.world.query2::<A, B>()
    }

    pub fn get_component<T: Component>(&self, entity: EntityId) -> Option<&T> {
        self.world.get_component::<T>(entity)
    }

    pub(crate) fn set_render_items(&mut self, render_items: Vec<RenderItem>) {
        self.renderer.set_render_items(render_items);
    }

    pub(crate) fn set_text_render_items(&mut self, text_render_items: Vec<TextRenderItem>){
        self.renderer.set_text_render_items(text_render_items);
    }

    pub(crate) fn set_camera(&mut self, camera: RenderCamera) {
        self.renderer.set_camera(camera);
    }

    pub(crate) fn set_lights(&mut self, lights: RenderLights) {
        self.renderer.set_lights(lights);
    }

    pub(crate) fn set_msaa(&mut self, msaa: Msaa) -> Result<()>{
        self.renderer.set_msaa(msaa)
    }

    pub(crate) unsafe fn create_text_mesh(
        &mut self,
        font: crate::FontAssetId,
        content: &str,
        font_size: f32,
        line_height: f32,
    ) -> Result<renderer_vulkan::GpuTextMesh> {
        let handle = self.resources.font_asset(font)
            .ok_or_else(|| anyhow!("font asset not found: {:?}", font))?.handle;
        self.renderer.create_text_mesh(handle, content, font_size, line_height)
    }

    pub(crate) unsafe fn destroy_text_mesh(
        &mut self,
        mesh: &mut renderer_vulkan::GpuTextMesh,
    ) -> Result<()> {
        self.renderer.destroy_text_mesh(mesh)
    }

    pub(crate) unsafe fn destroy_mesh(&mut self, mesh: renderer_vulkan::MeshHandle) -> Result<()> {
        self.renderer.destroy_mesh(mesh)
    }

    pub(crate) unsafe fn destroy_texture(&mut self, texture: renderer_vulkan::TextureHandle) -> Result<()>{
        self.renderer.destroy_texture(texture)
    }

    pub(crate) unsafe fn set_skybox(
        &mut self,
        mesh: renderer_vulkan::MeshHandle,
        texture: SkyboxTextureHandle,
    ) -> Result<()> {
        self.renderer.set_skybox(mesh, texture)
    }

    pub(crate) unsafe fn update_primitive_mesh(
        &mut self,
        mesh: PrimitiveMesh,
        shape: crate::PrimitiveShape,
    ) -> Result<()> {
        update_primitive_mesh(self.renderer, self.resources, mesh, shape)
    }

    pub(crate) unsafe fn create_primitive_mesh(
        &mut self,
        pending: PendingPrimitiveMeshComponent,
    ) -> Result<PrimitiveMesh> {
        let vertex_layout = pending.material.pipeline_key.required_vertex_layout();

        create_primitive_with_layout(
            self.renderer,
            self.resources,
            pending.shape,
            vertex_layout,
            pending.auto_release,
        )
    }

    pub(crate) fn register_primitive_mesh(&mut self, mesh: PrimitiveMesh) -> PrimitiveMesh {
        self.resources.register_primitive_mesh(mesh)
    }

    pub(crate) fn release_mesh(
        &mut self,
        asset_id: MeshAssetId,
    ) -> Option<renderer_vulkan::MeshHandle> {
        self.resources.release_mesh(asset_id)
    }

    pub(crate) fn drain_render_commands(&mut self) -> Vec<RenderCommand> {
        self.render_commands.drain().collect()
    }
}

impl AssetApi for RenderContext<'_> {
    fn resources(&self) -> &Resources {
        &self.resources
    }

    fn resources_mut(&mut self) -> &mut Resources {
        &mut self.resources
    }
}

impl crate::EntityApi for RenderContext<'_> {
    fn world(&self) -> &World { self.world }
    fn world_mut(&mut self) -> &mut World { self.world }
    fn resources(&self) -> &Resources { self.resources }
    fn resources_mut(&mut self) -> &mut Resources { self.resources }
    fn render_commands(&self) -> &RenderCommandQueue { self.render_commands }
    fn render_commands_mut(&mut self) -> &mut RenderCommandQueue { self.render_commands }
}

#[derive(Clone, Debug, Default)]
pub struct RenderSystem {
    pub(crate) skinning_entities: Vec<EntityId>, // index -> node Entity
    skin_indices: HashMap<EntityId, usize>, // node Entity -> index
    pub(crate) morph_entities: Vec<EntityId>,
    morph_indices: HashMap<EntityId, usize>,
}

fn visible_lights<T: Component>(world: &World) -> impl Iterator<Item = (EntityId, &T)> {
    let visibility = world.get_pool::<VisibilityComponent>();
    world.get_pool::<T>().into_iter().flat_map(|pool| pool.iter())
        .filter(move |(entity, _)| {
            visibility.and_then(|pool| pool.get(*entity)).is_none_or(|v| v.is_visible)
        })
}

fn collect_lights(world: &World) -> RenderLights {
    let mut lights = RenderLights::default();
    let transforms = world.get_pool::<GlobalTransformComponent>();
    let transform = |entity| transforms?.get(entity);
    let direction = |t: &GlobalTransformComponent| {
        let forward = t.matrix.x.truncate();
        let length2 = forward.magnitude2();
        (length2.is_finite() && length2 > 0.0).then(|| forward / length2.sqrt())
    };

    for (entity, light) in visible_lights::<PointLightComponent>(world) {
        let Some(t) = transform(entity) else { continue };
        lights.point_lights[lights.point_count] = RenderPointLight {
            position: t.matrix.w.truncate(),
            color: light.color,
            intensity: light.intensity,
            range: light.range,
        };
        lights.point_count += 1;
        if lights.point_count == lights.point_lights.len() { break }
    }

    for (entity, light) in visible_lights::<SpotLightComponent>(world) {
        let Some(t) = transform(entity) else { continue };
        let Some(direction) = direction(t) else { continue };
        lights.spot_lights[lights.spot_count] = RenderSpotLight {
            position: t.matrix.w.truncate(),
            direction,
            color: light.color,
            intensity: light.intensity,
            range: light.range,
            inner_angle: light.inner_angle,
            outer_angle: light.outer_angle,
        };
        lights.spot_count += 1;
        if lights.spot_count == lights.spot_lights.len() { break }
    }

    lights.directional = visible_lights::<DirectionalLightComponent>(world)
        .find_map(|(entity, light)| Some(RenderDirectionalLight {
            direction: direction(transform(entity)?)?,
            color: light.color,
            intensity: light.intensity,
        }));
    lights.ambient = visible_lights::<AmbientLightComponent>(world)
        .next().map(|(_, light)| RenderAmbientLight {
            color: light.color,
            intensity: light.intensity,
        });
    lights
}

impl RenderSystem {
    pub(crate) fn clear_deformations(&mut self) {
        self.skinning_entities.clear();
        self.skin_indices.clear();
        self.morph_entities.clear();
        self.morph_indices.clear();
    }

    fn skin_index(&mut self, world: &World, entity: EntityId) -> Option<usize> {
        let node = world.get_component::<ParentComponent>(entity)?.parent;
        world.get_component::<SkinningComponent>(node)?;
        Some(*self.skin_indices.entry(node).or_insert_with(|| {
            let index = self.skinning_entities.len();
            self.skinning_entities.push(node);
            index
        }))
    }

    fn morph_index(&mut self, world: &World, entity: EntityId) -> Option<usize> {
        let node = world.get_component::<ParentComponent>(entity)?.parent;
        world.get_component::<MorphComponent>(node)?;
        Some(*self.morph_indices.entry(node).or_insert_with(|| {
            let index = self.morph_entities.len();
            self.morph_entities.push(node);
            index
        }))
    }

    pub fn update(&mut self, context: &mut RenderContext<'_>) -> Result<()> {
        self.execute_render_commands(context)?;
        self.clear_deformations();

        // render entities whitch have MeshRenderer and Transform
        // if entity have Visibility and it is false, this entity is not be rendered
        let render_items = context
            .query2::<GlobalTransformComponent, MeshRendererComponent>()
            .map(|(entity, transform, mesh_renderer)| -> Result<RenderItem> { Ok(RenderItem {
                mesh_index: mesh_renderer.mesh,
                matrix: transform.matrix,
                material: mesh_renderer.material.to_render_material(context.resources())?,
                is_visible: context
                    .get_component::<VisibilityComponent>(entity)
                    .is_none_or(|visibility| visibility.is_visible),
                draw_order: context
                    .get_component::<DrawOrderComponent>(entity)
                    .map_or(0, |draw_order| draw_order.0),
                skin_index: self.skin_index(context.world, entity),
                morph_index: self.morph_index(context.world, entity),
            }) })
            .collect::<Result<Vec<_>>>()?;

        context.set_render_items(render_items);

        let render_camera =
            context
                .query2::<TransformComponent, CameraComponent>()
                .next()
                .map(|(_, transform, camera)| -> Result<RenderCamera> { Ok(RenderCamera {
                    position: transform.transform.position,
                    target: camera.target,
                    up: camera.view_up(transform.transform.position)?,
                    fov_y: camera.fov_y,
                    near: camera.near,
                    far: camera.far,
                }) }).transpose()?;

        if let Some(render_camera) = render_camera {
            context.set_camera(render_camera);
        }
        context.set_lights(collect_lights(context.world));

        Ok(())
    }

    pub fn execute_render_commands(&mut self, context: &mut RenderContext<'_>) -> Result<()> {
        let commands = context.drain_render_commands();

        for command in commands {
            match command {
                RenderCommand::DestroyMesh { mesh } => unsafe {
                    context.destroy_mesh(mesh)?;
                },
                RenderCommand::DestroyTexture { texture } => unsafe {
                    context.destroy_texture(texture)?;
                },
                RenderCommand::UpdatePrimitiveMesh { asset_id, shape } => {
                    let primitive_type = context
                        .primitive_type_from_asset_id(asset_id)
                        .ok_or_else(|| anyhow!("not found primitive_type from: {asset_id:?}"))?;

                    let vertex_layout = context
                        .vertex_layout_from_asset_id(asset_id)
                        .ok_or_else(|| anyhow!("not found primitive_type from: {asset_id:?}"))?;

                    if let Some(asset_id) =
                        context.primitive_asset_id(primitive_type, vertex_layout)
                    {
                        let primitive_mesh = PrimitiveMesh {
                            asset_id,
                            primitive_type,
                            vertex_layout,
                        };
                        unsafe {
                            context.update_primitive_mesh(primitive_mesh, shape)?;
                        }
                    }
                }
                RenderCommand::CreatePrimitiveMesh { entity } => {
                    let Some(pending) = context
                        .get_component::<PendingPrimitiveMeshComponent>(entity)
                        .cloned()
                    else {
                        continue;
                    };

                    // new mesh is created here (MeshAssetId)
                    let primitive_mesh = unsafe { context.create_primitive_mesh(pending.clone())? };

                    context.register_primitive_mesh(primitive_mesh);

                    let mesh = context.resources
                        .get_mesh_handle(primitive_mesh.asset_id)
                        .ok_or_else(|| {
                            anyhow!("mesh asset not found: {:?}", primitive_mesh.asset_id)
                        })?;

                    let result = MeshRendererComponent::new(mesh, pending.material).and_then(|renderer| {
                        context.add_component(entity, renderer.with_asset_id(primitive_mesh.asset_id))
                    });
                    if let Err(error) = result {
                        if let Some(mesh) = context.release_mesh(primitive_mesh.asset_id) {
                            context.render_commands.destroy_mesh(mesh);
                        }
                        return Err(error);
                    }
                    // Retain the renderer first; the pending component still owns its textures.
                    context.remove_component::<PendingPrimitiveMeshComponent>(entity);
                }
                RenderCommand::SetSkybox { mesh, texture } => unsafe {
                    context.set_skybox(mesh, texture)?;
                },
                RenderCommand::SetMsaa { samples } => {
                    context.set_msaa(samples)?;
                }
            }
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lights_use_world_transform_and_follow_visibility() {
        use cgmath::{Matrix4, vec3, vec4};
        let mut world = World::default();
        let entity = world.spawn();
        let mut matrix = Matrix4::from_translation(vec3(1.0, 2.0, 3.0));
        matrix.x = vec4(0.0, 2.0, 0.0, 0.0);
        world.add_component(entity, GlobalTransformComponent { matrix });
        world.add_component(entity, SpotLightComponent::default());
        world.add_component(entity, DirectionalLightComponent::default());
        let lights = collect_lights(&world);
        assert_eq!(lights.spot_count, 1);
        assert_eq!(lights.spot_lights[0].position, vec3(1.0, 2.0, 3.0));
        assert_eq!(lights.spot_lights[0].direction, vec3(0.0, 1.0, 0.0));
        assert_eq!(lights.directional.unwrap().direction, vec3(0.0, 1.0, 0.0));

        world.add_component(entity, VisibilityComponent { is_visible: false });
        let lights = collect_lights(&world);
        assert_eq!(lights.spot_count, 0);
        assert!(lights.directional.is_none());
    }

    #[test]
    fn morph_indices_share_nodes_and_reset_each_frame() {
        let mut world = World::default();
        let mut system = RenderSystem::default();
        let first = world.spawn();
        let second = world.spawn();
        for node in [first, second] {
            world.add_component(node, MorphComponent { weights: vec![0.5] });
        }
        let a = world.spawn();
        let b = world.spawn();
        let c = world.spawn();
        let ordinary = world.spawn();
        world.add_component(a, ParentComponent::new(first));
        world.add_component(b, ParentComponent::new(first));
        world.add_component(c, ParentComponent::new(second));
        assert_eq!(system.morph_index(&world, a), Some(0));
        assert_eq!(system.morph_index(&world, b), Some(0));
        assert_eq!(system.morph_index(&world, c), Some(1));
        assert_eq!(system.morph_index(&world, ordinary), None);
        world.add_component(ordinary, ParentComponent::new(a));
        assert_eq!(system.morph_index(&world, ordinary), None);
        assert_eq!(system.morph_entities, vec![first, second]);
        system.clear_deformations();
        assert!(system.morph_entities.is_empty());
        assert_eq!(system.morph_index(&world, c), Some(0));
        assert_eq!(system.morph_entities, vec![second]);
    }

    #[test]
    fn primitives_share_skin_indices_but_instances_do_not() {
        let mut world = World::default();
        let mut system = RenderSystem::default();
        let first = world.spawn();
        let second = world.spawn();
        for node in [first, second] {
            world.add_component(node, SkinningComponent {
                model_id: crate::GltfModelAssetId(0), skin_index: 0,
                joints: vec![], matrices: vec![],
            });
        }
        let a = world.spawn();
        let b = world.spawn();
        let c = world.spawn();
        let ordinary = world.spawn();
        world.add_component(a, ParentComponent::new(first));
        world.add_component(b, ParentComponent::new(first));
        world.add_component(c, ParentComponent::new(second));
        assert_eq!(system.skin_index(&world, a), Some(0));
        assert_eq!(system.skin_index(&world, b), Some(0));
        assert_eq!(system.skin_index(&world, c), Some(1));
        assert_eq!(system.skin_index(&world, ordinary), None);
        world.add_component(ordinary, ParentComponent::new(a));
        assert_eq!(system.skin_index(&world, ordinary), None);
        assert_eq!(system.skinning_entities, vec![first, second]);
        system.clear_deformations();
        assert!(system.skinning_entities.is_empty());
        assert_eq!(system.skin_index(&world, c), Some(0));
        assert_eq!(system.skinning_entities, vec![second]);
    }
}
