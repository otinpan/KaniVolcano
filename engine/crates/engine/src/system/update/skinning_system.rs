use anyhow::{Context, Result, ensure};
use cgmath::{Matrix4, SquareMatrix};

use super::{UpdateContext, UpdateSystem};
use crate::{EntityId, GlobalTransformComponent, Resources, SkinningComponent, World};

/// Computes mesh-local skinning matrices after TransformSystem.
#[derive(Clone, Debug, Default)]
pub struct SkinningSystem {
    entities: Vec<EntityId>,
    matrices: Vec<Matrix4<f32>>,
}

impl UpdateSystem for SkinningSystem {
    fn update(&mut self, context: &mut UpdateContext<'_>) -> Result<()> {
        self.update_world(context.world, context.resources)
    }
}

impl SkinningSystem {
    pub(crate) fn update_world(&mut self, world: &mut World, resources: &Resources) -> Result<()> {
        self.entities.clear();
        self.entities.extend(world.query1::<SkinningComponent>().map(|(entity, _)| entity));
        for &entity in &self.entities {
            self.matrices.clear();
            let skinning = world.get_component::<SkinningComponent>(entity)
                .context("SkinningComponent not found")?;
            let asset = resources.gltf_model_asset(skinning.model_id)
                .context("Skinning model asset not found")?;
            let skin = asset.source.skins.get(skinning.skin_index)
                .context("Invalid skin index")?;
            ensure!(skinning.joints.len() == skin.joints.len()
                && skinning.joints.len() == skin.inverse_bind_matrices.len(),
                "Skin joint and inverse bind matrix counts differ");
            let mesh_world = world.get_component::<GlobalTransformComponent>(entity)
                .context("Skinned node has no GlobalTransformComponent")?.matrix;
            let inverse_mesh = mesh_world.invert().context("Skinned node transform is not invertible")?;
            for (&joint, &inverse_bind) in skinning.joints.iter().zip(&skin.inverse_bind_matrices) {
                let joint_world = world.get_component::<GlobalTransformComponent>(joint)
                    .context("Skin joint has no GlobalTransformComponent")?.matrix;
                let matrix = inverse_mesh * joint_world * Matrix4::from(inverse_bind);
                let values: &[[f32; 4]; 4] = matrix.as_ref();
                ensure!(values.iter().flatten().all(|value| value.is_finite()),
                    "Skinning matrix contains non-finite values");
                self.matrices.push(matrix);
            }
            // Commit this node only after all its joints have been validated.
            let skinning = world.get_component_mut::<SkinningComponent>(entity)
                .context("SkinningComponent not found")?;
            skinning.matrices.clone_from(&self.matrices);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cgmath::vec3;
    use kani_volcano_animation::{GltfModel, ModelSkin};

    #[test]
    fn mesh_space_and_inverse_bind_are_applied_and_invalid_joint_preserves_pose() {
        let mut resources = Resources::default();
        let model_id = resources.insert_gltf_model_asset(GltfModel {
            skins: vec![ModelSkin {
                joints: vec![0, 1],
                inverse_bind_matrices: vec![Matrix4::from_translation(vec3(-2.0, 0.0, 0.0)).into(); 2],
                ..Default::default()
            }], ..Default::default()
        }, vec![], vec![], vec![], false).unwrap();
        let mut world = World::default();
        let mesh = world.spawn();
        let a = world.spawn();
        let b = world.spawn();
        world.add_component(mesh, GlobalTransformComponent {
            matrix: Matrix4::from_translation(vec3(10.0, 0.0, 0.0)) * Matrix4::from_scale(2.0),
        });
        for (joint, x) in [(a, 14.0), (b, 18.0)] {
            world.add_component(joint, GlobalTransformComponent {
                matrix: Matrix4::from_translation(vec3(x, 0.0, 0.0)) * Matrix4::from_scale(2.0),
            });
        }
        world.add_component(mesh, SkinningComponent {
            model_id, skin_index: 0, joints: vec![a, b], matrices: vec![],
        });
        let mut system = SkinningSystem::default();
        system.update_world(&mut world, &resources).unwrap();
        let expected = vec![Matrix4::identity(), Matrix4::from_translation(vec3(2.0, 0.0, 0.0))];
        assert_eq!(world.get_component::<SkinningComponent>(mesh).unwrap().matrices, expected);
        system.update_world(&mut world, &resources).unwrap();
        world.remove_component::<GlobalTransformComponent>(b);
        assert!(system.update_world(&mut world, &resources).is_err());
        assert_eq!(world.get_component::<SkinningComponent>(mesh).unwrap().matrices, expected);
        world.get_component_mut::<GlobalTransformComponent>(mesh).unwrap().matrix = Matrix4::from_scale(0.0);
        assert!(system.update_world(&mut world, &resources).is_err());
    }
}
