use crate::TransformComponent;
use anyhow::{Result, anyhow, bail, Context, ensure};
use cgmath::{vec3, InnerSpace, Matrix3, Matrix4, Quaternion};
use kani_volcano_animation::NodeTransform as ModelNodeTransform;
use kani_volcano_math::Transform;
use renderer_vulkan::PipelineKey;

use crate::{
    AssetApi, EntityApi, EntityId, Material, MeshAssetId, MeshRendererComponent, PrimitiveShape, VisibilityComponent,
    DrawOrderComponent, GltfModelAssetId, GltfModelRootComponent, ParentComponent, NodeTransformComponent,
    SkinningComponent, MorphComponent,
};
use crate::{
    TextComponent, TextPipeline,
};


pub type Vec3 = cgmath::Vector3<f32>;
pub type Vec2 = cgmath::Vector2<f32>;

fn spawn_gltf_node<A: EntityApi + ?Sized>(
    api: &mut A,
    model_id: GltfModelAssetId,
    index: usize,
    parent: EntityId,
    material_override: Option<Material>,
    created: &mut Vec<EntityId>,
    nodes: &mut [Option<EntityId>],
) -> Result<()> {
    ensure!(nodes.get(index).context("Invalid glTF node index")?.is_none(),
        "Repeated or cyclic glTF node: {index}");
    // Copy this node's instance data so Resources is no longer borrowed when spawning.
    let (transform, children, primitives, morph) = {
        let resources = api.resources();
        let asset = resources.gltf_model_asset(model_id).context("glTF model asset not found")?;
        let node = asset.source.nodes.get(index).context("Invalid glTF node index")?;
        let mut primitives = Vec::new();
        let mut morph = None;
        if let Some(mesh_index) = node.mesh {
            let mesh = asset.source.meshes.get(mesh_index).context("Invalid glTF mesh index")?;
            let target_count = mesh.primitives.first().map_or(0, |p| p.targets.len());
            if target_count > 0 {
                let weights = node.weights.as_ref().or(mesh.weights.as_ref());
                if let Some(weights) = weights {
                    ensure!(weights.len() == target_count, "Morph weight count must match target count");
                }
                morph = Some(MorphComponent {
                    weights: weights.cloned().unwrap_or_else(|| vec![0.0; target_count]),
                });
            }
            let ids = asset.meshes.get(mesh_index).context("Missing uploaded mesh")?;
            ensure!(ids.len() == mesh.primitives.len(), "Primitive/mesh asset counts differ");
            for (primitive, &id) in mesh.primitives.iter().zip(ids) {
                let mut material = match material_override {
                    Some(material) => material,
                    None => match primitive.material {
                        Some(index) => *asset.materials.get(index).context("Invalid material index")?,
                        None => Material {
                            metallic: 1.0, roughness: 1.0,
                            pipeline_key: PipelineKey::Pbr3D,
                            ..Material::default()
                        },
                    },
                };
                material.pipeline_key = if node.skin.is_some() {
                    PipelineKey::SkinnedPbr3D
                } else {
                    PipelineKey::Pbr3D
                };
                let handle = resources.get_mesh_handle(id).context("Mesh asset not found")?;
                primitives.push(MeshRendererComponent::new(handle, material)?.with_asset_id(id));
            }
        }
        // Use NodeTransform, because gltf model nodes use quaternion rotation, not to convert every time.
        (convert_node_transform(&node.transform)?, node.children.clone(), primitives, morph)
    };
    let entity = api.spawn();
    created.push(entity);
    nodes[index] = Some(entity);
    api.add_component(entity, ParentComponent::new(parent))?;
    api.add_component(entity, transform)?;
    if let Some(morph) = morph {
        api.add_component(entity, morph)?;
    }
    for renderer in primitives {
        let primitive = api.spawn();
        created.push(primitive);
        api.add_component(primitive, ParentComponent::new(entity))?;
        api.add_component(primitive, TransformComponent { transform: Transform::default() })?;
        api.add_component(primitive, renderer)?;
        api.add_component(primitive, VisibilityComponent::default())?;
    }
    for child in children {
        spawn_gltf_node(api, model_id, child, entity, material_override, created, nodes)?;
    }
    Ok(())
}

pub(in crate::system) fn convert_node_transform(source: &ModelNodeTransform) -> Result<NodeTransformComponent> {
    let (position, scale, rotation, expected) = match source {
        ModelNodeTransform::Trs {
            translation,
            rotation,
            scale,
        } => {
            let q = Quaternion::new(rotation[3], rotation[0], rotation[1], rotation[2]);
            ensure!(
                q.magnitude2().is_finite() && q.magnitude2() > 0.0,
                "Invalid quaternion"
            );
            let rotation = q.normalize();
            let position = vec3(translation[0], translation[1], translation[2]);
            let scale = vec3(scale[0], scale[1], scale[2]);
            let expected = Matrix4::from_translation(position)
                * Matrix4::from(rotation)
                * Matrix4::from_nonuniform_scale(scale.x, scale.y, scale.z);
            (position, scale, rotation, expected)
        }
        ModelNodeTransform::Matrix(values) => {
            let matrix = Matrix4::from(*values);
            let x = matrix.x.truncate();
            let y = matrix.y.truncate();
            let z = matrix.z.truncate();
            let mut scale = vec3(x.magnitude(), y.magnitude(), z.magnitude());
            ensure!(
                scale.x > 0.0 && scale.y > 0.0 && scale.z > 0.0,
                "Zero-scale matrix transforms cannot be decomposed; use TRS"
            );
            if x.cross(y).dot(z) < 0.0 {
                scale.x = -scale.x;
            }
            let rotation = Quaternion::from(Matrix3::from_cols(x / scale.x, y / scale.y, z / scale.z)).normalize();
            (matrix.w.truncate(), scale, rotation, matrix)
        }
    };
    let result = NodeTransformComponent {
        translation: position,
        scale,
        rotation,
    };
    let actual: [[f32; 4]; 4] = result.matrix().into();
    let expected: [[f32; 4]; 4] = expected.into();
    ensure!(
        actual
            .iter()
            .flatten()
            .zip(expected.iter().flatten())
            .all(|(&a, &b)| a.is_finite()
                && b.is_finite()
                && (a - b).abs() <= 1.0e-4 * b.abs().max(1.0)),
        "Node transform cannot be represented by TRS"
    );
    Ok(result)
}


pub trait ObjectApi: EntityApi + AssetApi {
    /// Replaces the material without rebuilding an existing mesh or its vertex colors.
    /// Pending primitives use the new material's vertex layout when generated.
    /// An incompatible existing mesh returns an error without changing its material.
    fn set_material(&mut self, entity: EntityId, material: Material) -> Result<()> {
        anyhow::ensure!(self.is_entity_registered(entity), "entity not found: {entity:?}");

        if let Some(renderer) = self.get_component::<MeshRendererComponent>(entity) {
            anyhow::ensure!(
                renderer.mesh.vertex_layout == material.pipeline_key.required_vertex_layout(),
                "Material pipeline {:?} does not match mesh vertex layout {:?}.",
                material.pipeline_key,
                renderer.mesh.vertex_layout
            );
        } else if !self.has_component::<crate::PendingPrimitiveMeshComponent>(entity) {
            bail!("entity {entity:?} has no MeshRendererComponent or PendingPrimitiveMeshComponent");
        }

        let old_materials = [
            self.get_component::<MeshRendererComponent>(entity).map(|renderer| renderer.material),
            self.get_component::<crate::PendingPrimitiveMeshComponent>(entity).map(|pending| pending.material),
        ].map(|old| old.filter(|old| *old != material));
        let count = old_materials.iter().flatten().count();
        if count == 0 { return Ok(()); }

        let resources = AssetApi::resources_mut(self);
        // If both components exist, validate the combined increment before either retain.
        if count == 2 {
            let ids = [material.base_color_texture, material.metallic_roughness_texture,
                material.normal_texture, material.emissive_texture, material.occlusion_texture];
            for (id, asset) in resources.texture_assets() {
                if ids.contains(&Some(id)) {
                    ensure!(asset.ref_count.checked_add(count).is_some(), "Texture reference count exhausted: {id:?}");
                }
            }
        }
        for _ in 0..count {
            resources.retain_material_textures(&material)?;
        }

        if old_materials[0].is_some() {
            self.world_mut().get_component_mut::<MeshRendererComponent>(entity).unwrap().material = material;
        }
        if old_materials[1].is_some() {
            self.world_mut().get_component_mut::<crate::PendingPrimitiveMeshComponent>(entity).unwrap().material = material;
        }
        for old in old_materials.into_iter().flatten() {
            for texture in AssetApi::resources_mut(self).release_material_textures(&old) {
                EntityApi::render_commands_mut(self).destroy_texture(texture);
            }
        }
        Ok(())
    }

    fn spawn_model(
        &mut self,
        model_name: &str,
        transform: Transform,
        material: Material,
    ) -> Result<EntityId> {
        let asset_id = self.model_asset_id(model_name)?;

        let mesh = AssetApi::resources(self)
            .get_mesh_handle(asset_id)
            .ok_or_else(|| anyhow!("mesh asset not found: {asset_id:?}"))?;

        let mesh_renderer = MeshRendererComponent::new(mesh, material)?.with_asset_id(asset_id);
        let entity = self.spawn();
        if let Err(error) = self.add_component(entity, mesh_renderer) {
            self.world_mut().despawn(entity);
            return Err(error);
        }
        self.add_component(entity, TransformComponent { transform: transform })?;
        self.add_component(entity, VisibilityComponent::default())?;
        self.set_tags(entity, ["Model", model_name]);

        Ok(entity)
    }

    /// Spawns the default scene (or first scene) with local node transforms.
    /// None uses imported materials; Some overrides every primitive.
    fn spawn_gltf_model(
        &mut self,
        model_name: &str,
        transform: Transform,
        material: Option<Material>,
    ) -> Result<EntityId>{
        let asset_id=self.gltf_model_asset_id(model_name)?;

        // Preserve source node indices, including nodes outside the selected scene.
        let (roots, mut nodes) = {
            let asset = AssetApi::resources(self).gltf_model_asset(asset_id)
                .context("glTF model asset not found")?;
            let roots = asset.source.scenes.get(asset.source.default_scene.unwrap_or(0))
                .context("glTF model has no valid scene")?.roots.clone();
            (roots, vec![None; asset.source.nodes.len()])
        };
        let root = self.spawn();
        self.add_component(root, TransformComponent { transform: transform })?;
        let mut created = vec![root];
        let result = (|| {
            for node in roots {
                spawn_gltf_node(self, asset_id, node, root, material, &mut created, &mut nodes)?;
            }
            // attach skins to ench node entities
            // Resolve joints only after all nodes in the scene have been spawned.
            for (index, &entity) in nodes.iter().enumerate() {
                let Some(entity) = entity else { continue; };
                let skinning = {
                    let asset = AssetApi::resources(self).gltf_model_asset(asset_id)
                        .context("glTF model asset not found")?;
                    let Some(skin_index) = asset.source.nodes[index].skin else { continue; };
                    let skin = asset.source.skins.get(skin_index).context("Invalid glTF skin index")?;
                    ensure!(skin.inverse_bind_matrices.len() == skin.joints.len(),
                        "Inverse bind matrix count must match joint count");
                    let joints = skin.joints.iter().map(|&node| {
                        nodes.get(node).copied().flatten()
                            .with_context(|| format!("Skin joint node {node} was not spawned"))
                    }).collect::<Result<Vec<_>>>()?;
                    SkinningComponent {
                        model_id: asset_id,
                        skin_index,
                        matrices: vec![Matrix4::from_scale(1.0); joints.len()],
                        joints,
                    }
                };
                self.add_component(entity, skinning)?;
            }
            // Commit model ownership last so failed spawns keep the loaded asset available.
            self.add_component(root, GltfModelRootComponent::new(asset_id, nodes))?;
            Ok(())
        })();
        if let Err(error) = result {
            for entity in created.into_iter().rev() {
                self.remove_component::<MeshRendererComponent>(entity);
                self.world_mut().despawn(entity);
            }
            return Err(error);
        }
        Ok(root)
    }


    fn spawn_text_ui2d(
        &mut self,
        font_name: &str,
        text: &str,
        font_size: f32,
        line_height: f32,
        position: Vec2,
        scale: Vec2,
        rotation: f32,
        color: Vec3,
        alpha: f32,
    ) -> Result<EntityId> {
        anyhow::ensure!(
            font_size.is_finite() && font_size > 0.0,
            "font size must be finite and positive"
        );
        anyhow::ensure!(
            line_height.is_finite() && line_height > 0.0,
            "line height must be finite and positive"
        );
        anyhow::ensure!(
            alpha.is_finite() && (0.0..=1.0).contains(&alpha),
            "alpha must be between 0 and 1"
        );

        let font = self.font_asset_id(font_name)?;

        let entity = self.spawn();

        self.add_component(entity, TextComponent {
            content: text.to_string(),
            font,
            font_size,
            line_height,
            color,
            alpha,
            text_pipeline: TextPipeline::Ui2D,
        })?;

        let transform=Transform{
            position: vec3(position.x, position.y,0.0),
            rotation: vec3(0.0,0.0,rotation),
            scale: vec3(scale.x,scale.y,0.0),
        };

        self.add_component(entity, TransformComponent { transform: transform })?;
        self.add_component(entity, VisibilityComponent::default())?;

        Ok(entity)
    }

    fn spawn_text_3d(
        &mut self,
        font_name: &str,
        text: &str,
        font_size: f32,
        line_height: f32,
        position: Vec3,
        scale: Vec3,
        rotation: Vec3,
        color: Vec3,
        alpha: f32,
    ) -> Result<EntityId>{
        anyhow::ensure!(
            font_size.is_finite() && font_size > 0.0,
            "font size must be finite and positive"
        );
        anyhow::ensure!(
            line_height.is_finite() && line_height > 0.0,
            "line height must be finite and positive"
        );
        anyhow::ensure!(
            alpha.is_finite() && (0.0..=1.0).contains(&alpha),
            "alpha must be between 0 and 1"
        );

        let font=self.font_asset_id(font_name)?;

        let entity=self.spawn();

        self.add_component(entity, TextComponent{
            content: text.to_string(),
            font,
            font_size,
            line_height,
            color,
            alpha,
            text_pipeline: TextPipeline::World3D,
        })?;

        let transform=Transform{
            position: position,
            rotation: rotation,
            scale: scale,
        };

        self.add_component(entity, TransformComponent { transform: transform })?;
        self.add_component(entity,VisibilityComponent::default())?;

        Ok(entity)
    }


    fn spawn_primitive_from_mesh(
        &mut self,
        asset_id: MeshAssetId,
        material: Material,
        transform: Transform,
    ) -> Result<EntityId>;

    fn primitive_material(
        &self,
        color: Vec3,
        alpha: f32,
        texture: Option<&str>,
        pipeline_key: PipelineKey,
    ) -> Result<Material>;

    fn spawn_shape_with_material(
        &mut self,
        shape: PrimitiveShape,
        transform: Transform,
        material: Material,
        auto_release: bool,
    ) -> Result<EntityId>;

    fn spawn_triangle_3d(
        &mut self,
        p0: Vec3,
        p1: Vec3,
        p2: Vec3,
        color: Vec3,
        alpha: f32,
        texture: Option<&str>,
        pipeline_key: PipelineKey,
    ) -> Result<EntityId> {
        let material = self.primitive_material(color, alpha, texture, pipeline_key)?;
        let center = (p0 + p1 + p2) / 3.0;
        let shape = PrimitiveShape::Triangle {
            points: [p0 - center, p1 - center, p2 - center],
        color: material.base_color.truncate(),
        };
        let transform = Transform {
            position: center,
            ..Default::default()
        };

        self.spawn_shape_with_material(shape, transform, material, true)
    }

    fn spawn_triangle_2d(
        &mut self,
        p0: Vec2,
        p1: Vec2,
        p2: Vec2,
        color: Vec3,
        alpha: f32,
        texture: Option<&str>,
    ) -> Result<EntityId> {
        self.spawn_triangle_3d(
            vec3(0.0, p0.x, p0.y),
            vec3(0.0, p1.x, p1.y),
            vec3(0.0, p2.x, p2.y),
            color,
            alpha,
            texture,
            PipelineKey::Ui2D,
        )
    }

    fn spawn_rectangle_3d(
        &mut self,
        pos: Vec3,
        width: f32,
        height: f32,
        rotation: Vec3,
        color: Vec3,
        alpha: f32,
        texture: Option<&str>,
        pipeline_key: PipelineKey,
    ) -> Result<EntityId> {
        let material = self.primitive_material(color, alpha, texture, pipeline_key)?;
        let half_width = width * 0.5;
        let half_height = height * 0.5;
        let shape = PrimitiveShape::Rectangle {
            points: [
                vec3(0.0, -half_width, half_height),
                vec3(0.0, -half_width, -half_height),
                vec3(0.0, half_width, -half_height),
                vec3(0.0, half_width, half_height),
            ],
        color: material.base_color.truncate(),
        };
        let transform = Transform {
            position: pos,
            rotation,
            ..Default::default()
        };

        self.spawn_shape_with_material(shape, transform, material, true)
    }

    fn spawn_rectangle_2d(
        &mut self,
        pos: Vec2,
        width: f32,
        height: f32,
        rotation: f32,
        color: Vec3,
        alpha: f32,
        texture: Option<&str>,
    ) -> Result<EntityId> {
        self.spawn_rectangle_3d(
            vec3(0.0, pos.x, pos.y),
            width,
            height,
            vec3(rotation, 0.0, 0.0),
            color,
            alpha,
            texture,
            PipelineKey::Ui2D,
        )
    }

    fn spawn_cube_3d(
        &mut self,
        pos: Vec3,
        length: f32,
        rotation: Vec3,
        color: Vec3,
        alpha: f32,
        texture: Option<&str>,
        pipeline_key: PipelineKey,
    ) -> Result<EntityId> {
        let material = self.primitive_material(color, alpha, texture, pipeline_key)?;
        let h = length * 0.5;
        let shape = PrimitiveShape::Cube {
            points: [
                vec3(h, -h, h),
                vec3(h, h, h),
                vec3(-h, h, h),
                vec3(-h, -h, h),
                vec3(h, -h, -h),
                vec3(h, h, -h),
                vec3(-h, h, -h),
                vec3(-h, -h, -h),
            ],
        color: material.base_color.truncate(),
        };
        let transform = Transform {
            position: pos,
            rotation,
            ..Default::default()
        };

        self.spawn_shape_with_material(shape, transform, material, true)
    }

    fn spawn_cuboid_3d(
        &mut self,
        pos: Vec3,
        width: f32,
        depth: f32,
        height: f32,
        rotation: Vec3,
        color: Vec3,
        alpha: f32,
        texture: Option<&str>,
        pipeline_key: PipelineKey,
    ) -> Result<EntityId> {
        let material =
            self.primitive_material(color, alpha, texture, pipeline_key)?;

        let w = width * 0.5;
        let d = depth * 0.5;
        let h = height * 0.5;

        let shape = PrimitiveShape::Cube {
            points: [
                vec3(w, -h, d),
                vec3(w, h, d),
                vec3(-w, h, d),
                vec3(-w, -h, d),
                vec3(w, -h, -d),
                vec3(w, h, -d),
                vec3(-w, h, -d),
                vec3(-w, -h, -d),
            ],
        color: material.base_color.truncate(),
        };

        let transform = Transform {
            position: pos,
            rotation,
            ..Default::default()
        };

        self.spawn_shape_with_material(shape, transform, material, true)
    }

    fn spawn_circle_3d(
        &mut self,
        pos: Vec3,
        radius: f32,
        segments: u32,
        color: Vec3,
        alpha: f32,
        texture: Option<&str>,
        pipeline_key: PipelineKey,
    ) -> Result<EntityId> {
        let material = self.primitive_material(color, alpha, texture, pipeline_key)?;
        let shape = PrimitiveShape::Circle {
            radius,
            segments,
        color: material.base_color.truncate(),
        };
        let transform = Transform {
            position: pos,
            ..Default::default()
        };

        self.spawn_shape_with_material(shape, transform, material, true)
    }

    fn spawn_circle_2d(
        &mut self,
        pos: Vec2,
        radius: f32,
        segments: u32,
        color: Vec3,
        alpha: f32,
        texture: Option<&str>,
    ) -> Result<EntityId> {
        self.spawn_circle_3d(
            vec3(0.0, pos.x, pos.y),
            radius,
            segments,
            color,
            alpha,
            texture,
            PipelineKey::Ui2D,
        )
    }

    fn spawn_polygon_3d(
        &mut self,
        points: Vec<Vec3>,
        color: Vec3,
        alpha: f32,
        texture: Option<&str>,
        pipeline_key: PipelineKey,
    ) -> Result<EntityId> {
        if points.is_empty() {
            bail!("Polygon must have at least one point.");
        }

        let material = self.primitive_material(color, alpha, texture, pipeline_key)?;
        let center = points.iter().copied().sum::<Vec3>() / points.len() as f32;
        let local_points = points.iter().map(|p| *p - center).collect::<Vec<_>>();
        let shape = PrimitiveShape::Polygon {
            points: local_points,
        color: material.base_color.truncate(),
        };
        let transform = Transform {
            position: center,
            ..Default::default()
        };

        self.spawn_shape_with_material(shape, transform, material, true)
    }

    fn spawn_polygon_2d(
        &mut self,
        points: Vec<Vec2>,
        color: Vec3,
        alpha: f32,
        texture: Option<&str>,
    ) -> Result<EntityId> {
        let points = points.into_iter().map(|p| vec3(0.0, p.x, p.y)).collect();
        self.spawn_polygon_3d(points, color, alpha, texture, PipelineKey::Ui2D)
    }

    fn spawn_sphere_3d(
        &mut self,
        center: Vec3,
        radius: f32,
        rings: u32,
        segments: u32,
        color: Vec3,
        alpha: f32,
        texture: Option<&str>,
        pipeline_key: PipelineKey,
    ) -> Result<EntityId> {
        let material = self.primitive_material(color, alpha, texture, pipeline_key)?;
        let shape = PrimitiveShape::Sphere {
            radius,
            rings,
            segments,
        color: material.base_color.truncate(),
        };
        let transform = Transform {
            position: center,
            ..Default::default()
        };

        self.spawn_shape_with_material(shape, transform, material, true)
    }

    fn spawn_line_3d(
        &mut self,
        pos0: Vec3,
        pos1: Vec3,
        color: Vec3,
        alpha: f32,
    ) -> Result<EntityId> {
        let material = self.primitive_material(color, alpha, None, PipelineKey::DebugLine3D)?;
        let center = (pos0 + pos1) / 2.0;
        let shape = PrimitiveShape::Line {
            pos0: pos0 - center,
            pos1: pos1 - center,
        color: material.base_color.truncate(),
        };
        let transform = Transform {
            position: center,
            ..Default::default()
        };

        self.spawn_shape_with_material(shape, transform, material, true)
    }

    fn spawn_line_2d(
        &mut self,
        pos0: Vec2,
        pos1: Vec2,
        color: Vec3,
        width: f32,
        alpha: f32,
    ) -> Result<EntityId> {
        let from = vec3(0.0, pos0.x, pos0.y);
        let to = vec3(0.0, pos1.x, pos1.y);
        let center = (from + to) / 2.0;
        let delta = to - from;
        let length = (delta.y * delta.y + delta.z * delta.z).sqrt();
        let rotation = vec3((-delta.y).atan2(delta.z).to_degrees(), 0.0, 0.0);

        self.spawn_rectangle_3d(
            center,
            width,
            length,
            rotation,
            color,
            alpha,
            None,
            PipelineKey::Ui2D,
        )
    }

    fn set_draw_order(&mut self, entity: EntityId, order: i32) -> Result<()> {
        self.add_component(entity, DrawOrderComponent(order))?;
        Ok(())
    }
}


#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Input, Resources, SceneContext, SceneId, Scheduler, Time, World, TextureAssetId};
    use kani_volcano_animation::{GltfModel, ModelScene, ModelNode, ModelMesh, ModelPrimitive};
    use renderer_vulkan::{MeshHandle, TextureHandle, VertexLayout};

    fn with_context(test: impl FnOnce(&mut SceneContext<'_>)) {
        let mut world = World::default();
        let mut resources = Resources::default();
        let mut scheduler = Scheduler::default();
        let input = Input::default();
        let time = Time::default();
        test(&mut SceneContext::new(SceneId(1), &mut world, &input, &time,
            &mut resources, &mut scheduler));
    }

    fn texture_count(context: &SceneContext<'_>, id: TextureAssetId) -> usize {
        AssetApi::resources(context).texture_assets().find(|(key, _)| *key == id).unwrap().1.ref_count
    }

    #[test]
    fn node_conversion_preserves_quaternion_trs_and_rejects_shear() {
        use cgmath::{Rotation3, Deg};
        let rotation = Quaternion::from_angle_y(Deg(90.0));
        let expected = NodeTransformComponent {
            translation: vec3(1.0, 2.0, 3.0), rotation, scale: vec3(-2.0, 3.0, 4.0),
        };
        let source = ModelNodeTransform::Trs {
            translation: [1.0, 2.0, 3.0],
            rotation: [rotation.v.x, rotation.v.y, rotation.v.z, rotation.s],
            scale: [-2.0, 3.0, 4.0],
        };
        let matrix: [[f32; 4]; 4] = expected.matrix().into();
        for source in [source, ModelNodeTransform::Matrix(matrix)] {
            let actual: [[f32; 4]; 4] = convert_node_transform(&source).unwrap().matrix().into();
            assert!(actual.iter().flatten().zip(matrix.iter().flatten())
                .all(|(a, b)| (a - b).abs() < 1.0e-4));
        }
        let mut shear: [[f32; 4]; 4] = NodeTransformComponent::default().matrix().into();
        shear[1][0] = 0.5;
        assert!(convert_node_transform(&ModelNodeTransform::Matrix(shear)).is_err());
        assert!(convert_node_transform(&ModelNodeTransform::Trs {
            translation: [0.0; 3], rotation: [0.0; 4], scale: [1.0; 3],
        }).is_err());
    }

    #[test]
    fn material_changes_preserve_shared_textures_and_reject_invalid_assets() {
        for pending in [false, true] {
            with_context(|context| {
                let resources = AssetApi::resources_mut(context);
                let shared = resources.insert_texture_asset(TextureHandle(1), true);
                let old_texture = resources.insert_texture_asset(TextureHandle(2), true);
                let new_texture = resources.insert_texture_asset(TextureHandle(3), true);
                let old = Material { base_color_texture: Some(shared),
                    emissive_texture: Some(old_texture), ..Material::default() };
                let entity = context.spawn();
                if pending {
                    context.add_component(entity, crate::PendingPrimitiveMeshComponent {
                        shape: PrimitiveShape::Sphere { radius: 1.0, rings: 8, segments: 8,
                            color: old.base_color.truncate() },
                        material: old, auto_release: true,
                    }).unwrap();
                } else {
                    context.add_component(entity, MeshRendererComponent::new(MeshHandle::new(0, VertexLayout::Lit3D), old).unwrap()).unwrap();
                }
                let current = |context: &SceneContext<'_>| {
                    if pending { context.get_component::<crate::PendingPrimitiveMeshComponent>(entity).unwrap().material }
                    else { context.get_component::<MeshRendererComponent>(entity).unwrap().material }
                };
                let new = Material { emissive_texture: Some(new_texture), normal_texture: Some(shared), ..old };
                let invalid = Material { occlusion_texture: Some(TextureAssetId(99)), ..new };
                assert!(context.set_material(entity, invalid).is_err());
                assert_eq!(current(context), old);
                assert_eq!(texture_count(context, shared), 1);
                assert_eq!(texture_count(context, new_texture), 0);
                context.set_material(entity, new).unwrap();
                assert_eq!(current(context), new);
                assert_eq!(texture_count(context, shared), 1);
                assert_eq!(texture_count(context, new_texture), 1);
                assert!(AssetApi::resources(context).get_texture_handle(old_texture).is_none());
                let commands: Vec<_> = EntityApi::render_commands_mut(context).drain().collect();
                assert!(matches!(commands.as_slice(),
                    [crate::RenderCommand::DestroyTexture { texture }] if *texture == TextureHandle(2)));
                context.set_material(entity, new).unwrap();
                assert_eq!(texture_count(context, shared), 1);
                assert_eq!(EntityApi::render_commands_mut(context).drain().count(), 0);
            });
        }
    }

    #[test]
    fn model_spawn_retains_textures_only_after_validation() {
        with_context(|context| {
            let resources = AssetApi::resources_mut(context);
            let mesh = resources.register_model("model", MeshHandle::new(0, VertexLayout::Lit3D), true);
            let texture = resources.insert_texture_asset(TextureHandle(1), true);
            let material = Material { base_color_texture: Some(texture),
                emissive_texture: Some(texture), ..Material::default() };
            let invalid = Material { normal_texture: Some(TextureAssetId(99)), ..material };
            assert!(context.spawn_model("model", Transform::default(), invalid).is_err());
            let resources = AssetApi::resources(context);
            assert_eq!(resources.mesh_assets().find(|(id, _)| *id == mesh).unwrap().1.ref_count, 0);
            assert_eq!(texture_count(context, texture), 0);
            assert_eq!(context.query1::<MeshRendererComponent>().count(), 0);
            context.spawn_model("model", Transform::default(), material).unwrap();
            assert_eq!(texture_count(context, texture), 1);
            assert_eq!(context.query1::<MeshRendererComponent>().count(), 1);
        });
    }

    #[test]
    fn gltf_spawn_retains_per_primitive_and_rolls_back_invalid_textures() {
        with_context(|context| {
            let resources = AssetApi::resources_mut(context);
            let texture = resources.insert_texture_asset(TextureHandle(1), true);
            let material = Material { base_color_texture: Some(texture),
                emissive_texture: Some(texture), ..Material::default() };
            let source = GltfModel {
                scenes: vec![ModelScene { roots: vec![0], ..Default::default() }],
                nodes: vec![
                    ModelNode { mesh: Some(0), children: vec![2], ..Default::default() },
                    ModelNode::default(), // Not part of the selected scene.
                    ModelNode::default(), // A node without a mesh still needs an Entity.
                ],
                meshes: vec![ModelMesh { primitives: (0..2).map(|_| ModelPrimitive {
                    material: Some(0), ..Default::default()
                }).collect(), ..Default::default() }],
                ..Default::default()
            };
            let model = resources.register_gltf_model("model", source,
                vec![vec![MeshHandle::new(0, VertexLayout::Lit3D), MeshHandle::new(1, VertexLayout::Lit3D)]],
                vec![material], vec![crate::resources::GltfTextureAsset { srgb: Some(texture), linear: None }], true).unwrap();
            let invalid = Material { normal_texture: Some(TextureAssetId(99)), ..material };
            assert!(context.spawn_gltf_model("model", Transform::default(), Some(invalid)).is_err());
            assert_eq!(texture_count(context, texture), 1);
            assert_eq!(context.query1::<MeshRendererComponent>().count(), 0);
            assert_eq!(AssetApi::resources(context).gltf_model_asset(model).unwrap().ref_count, 0);
            let first = context.spawn_gltf_model("model", Transform::default(), None).unwrap();
            assert_eq!(texture_count(context, texture), 3);
            let second = context.spawn_gltf_model("model", Transform::default(), Some(material)).unwrap();
            assert_eq!(texture_count(context, texture), 5);
            for root in [first, second] {
                let nodes = &context.get_component::<GltfModelRootComponent>(root).unwrap().nodes;
                assert_eq!(nodes.len(), 3);
                assert_eq!(nodes[1], None);
                let parent = nodes[0].unwrap();
                let child = nodes[2].unwrap();
                assert!(context.has_component::<TransformComponent>(root));
                assert!(context.has_component::<NodeTransformComponent>(parent));
                assert!(context.has_component::<NodeTransformComponent>(child));
                assert!(!context.has_component::<TransformComponent>(parent));
                assert_eq!(context.get_component::<ParentComponent>(parent).unwrap().parent, root);
                assert_eq!(context.get_component::<ParentComponent>(child).unwrap().parent, parent);
                assert!(!context.has_component::<MeshRendererComponent>(parent));
                assert_eq!(context.query2::<ParentComponent, MeshRendererComponent>()
                    .filter(|(_, link, _)| link.parent == parent).count(), 2);
            }
            assert_ne!(context.get_component::<GltfModelRootComponent>(first).unwrap().nodes[0],
                context.get_component::<GltfModelRootComponent>(second).unwrap().nodes[0]);
        });
    }

    #[test]
    fn gltf_spawn_initializes_morph_weights_per_node_and_instance() {
        for (node_weights, mesh_weights, expected) in [
            (Some(vec![0.8]), Some(vec![0.3]), vec![0.8]),
            (None, Some(vec![0.3]), vec![0.3]),
            (None, None, vec![0.0]),
        ] {
            with_context(|context| {
                let source = GltfModel {
                    scenes: vec![ModelScene { roots: vec![0], ..Default::default() }],
                    nodes: vec![ModelNode { mesh: Some(0), weights: node_weights, ..Default::default() }],
                    meshes: vec![ModelMesh {
                        weights: mesh_weights,
                        primitives: vec![ModelPrimitive {
                            targets: vec![kani_volcano_animation::ModelMorphTarget::default()],
                            ..Default::default()
                        }],
                        ..Default::default()
                    }],
                    ..Default::default()
                };
                AssetApi::resources_mut(context).register_gltf_model("morph", source,
                    vec![vec![MeshHandle::new(0, VertexLayout::Lit3D)]], vec![], vec![], false).unwrap();
                let a = context.spawn_gltf_model("morph", Transform::default(), None).unwrap();
                let b = context.spawn_gltf_model("morph", Transform::default(), None).unwrap();
                let node_a = context.get_component::<GltfModelRootComponent>(a).unwrap().nodes[0].unwrap();
                let node_b = context.get_component::<GltfModelRootComponent>(b).unwrap().nodes[0].unwrap();
                assert!(!context.has_component::<MorphComponent>(a));
                assert_eq!(context.get_component::<MorphComponent>(node_a).unwrap().weights, expected);
                context.world_mut().get_component_mut::<MorphComponent>(node_a).unwrap().weights[0] = 2.0;
                assert_eq!(context.get_component::<MorphComponent>(node_b).unwrap().weights, expected);
            });
        }
    }

    #[test]
    fn gltf_node_mapping_rejects_cycles_duplicates_and_invalid_indices() {
        for children in [vec![0], vec![1, 1], vec![99]] {
            with_context(|context| {
                let source = GltfModel {
                    scenes: vec![ModelScene { roots: vec![0], ..Default::default() }],
                    nodes: vec![ModelNode { children, ..Default::default() }, ModelNode::default()],
                    ..Default::default()
                };
                let model = AssetApi::resources_mut(context).register_gltf_model(
                    "invalid", source, vec![], vec![], vec![], true).unwrap();
                assert!(context.spawn_gltf_model("invalid", Transform::default(), None).is_err());
                assert_eq!(context.entity_count(), 0);
                assert_eq!(AssetApi::resources(context).gltf_model_asset(model).unwrap().ref_count, 0);
            });
        }
    }

    #[test]
    fn gltf_skinning_resolves_later_nodes_per_instance_and_rolls_back_errors() {
        for (skin_index, joint_index) in [(0, 1), (1, 1), (0, 2), (0, 99)] {
            with_context(|context| {
                // Empty mesh isolates spawn bookkeeping from GPU/pipeline setup.
                let source = GltfModel {
                    scenes: vec![ModelScene { roots: vec![0, 1], ..Default::default() }],
                    nodes: vec![
                        ModelNode { mesh: Some(0), skin: Some(skin_index), ..Default::default() },
                        ModelNode::default(),
                        ModelNode::default(), // Not in this scene.
                    ],
                    meshes: vec![ModelMesh::default()],
                    skins: vec![kani_volcano_animation::ModelSkin {
                        joints: vec![joint_index],
                        inverse_bind_matrices: vec![Matrix4::from_scale(1.0).into()],
                        ..Default::default()
                    }],
                    ..Default::default()
                };
                let model = AssetApi::resources_mut(context).register_gltf_model(
                    "skin", source, vec![vec![]], vec![], vec![], false).unwrap();
                let result = context.spawn_gltf_model("skin", Transform::default(), None);
                if skin_index != 0 || joint_index != 1 {
                    assert!(result.is_err());
                    assert_eq!(context.entity_count(), 0);
                    assert_eq!(AssetApi::resources(context).gltf_model_asset(model).unwrap().ref_count, 0);
                    return;
                }
                let first = result.unwrap();
                let second = context.spawn_gltf_model("skin", Transform::default(), None).unwrap();
                let mut joint_entities = Vec::new();
                for root in [first, second] {
                    let nodes = &context.get_component::<GltfModelRootComponent>(root).unwrap().nodes;
                    let skin = context.get_component::<SkinningComponent>(nodes[0].unwrap()).unwrap();
                    assert_eq!(skin.model_id, model);
                    assert_eq!(skin.skin_index, 0);
                    assert_eq!(skin.joints, vec![nodes[1].unwrap()]);
                    assert_eq!(skin.matrices, vec![Matrix4::from_scale(1.0)]);
                    assert!(!context.has_component::<SkinningComponent>(root));
                    joint_entities.push(skin.joints[0]);
                }
                assert_ne!(joint_entities[0], joint_entities[1]);
                assert_eq!(AssetApi::resources(context).gltf_model_asset(model).unwrap().ref_count, 2);
            });
        }
    }
}
