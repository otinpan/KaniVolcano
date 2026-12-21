use anyhow::{Context, Result, ensure};
use kani_volcano_animation::{GltfModel, ModelNode};
use crate::component::AnimationTransition;
use crate::{AnimationValues, GltfModelAssetId, MorphComponent, NodeTransformComponent};
use crate::{AnimationAssetId, AnimationPlayerComponent, AnimationSource, AssetApi, EntityApi, EntityId, GltfModelRootComponent};

pub trait AnimationApi: EntityApi + AssetApi {
    /// Includes nodes outside the instantiated scene.
    fn model_node_count(&self, model_id: GltfModelAssetId) -> Result<usize> {
        Ok(model_by_id(self, model_id)?.nodes.len())
    }

    /// Unnamed nodes return None.
    fn model_node_name(&self, model_id: GltfModelAssetId, index: usize) -> Result<Option<&str>> {
        Ok(model_node(self, model_id, index)?.name.as_deref())
    }

    /// Returns the first exact match in glTF node order.
    fn model_node_index(&self, model_id: GltfModelAssetId, name: &str) -> Result<usize> {
        model_by_id(self, model_id)?.nodes.iter()
            .position(|node| node.name.as_deref() == Some(name))
            .with_context(|| format!("Model node not found: {name}"))
    }

    /// Initial local pose, independent of the current animation.
    fn model_node_transform(&self, model_id: GltfModelAssetId, index: usize) -> Result<NodeTransformComponent> {
        super::object_api::convert_node_transform(&model_node(self, model_id, index)?.transform)
    }

    /// Direct child node indices in glTF order.
    fn model_node_children(&self, model_id: GltfModelAssetId, index: usize) -> Result<&[usize]> {
        Ok(&model_node(self, model_id, index)?.children)
    }

    /// Returns zero for nodes without a mesh or morph targets.
    fn model_node_morph_target_count(&self, model_id: GltfModelAssetId, index: usize) -> Result<usize> {
        Ok(node_morph(model_by_id(self, model_id)?, index)?.0)
    }

    /// Borrows initial node weights, falling back to mesh weights.
    /// None means no explicit weights; each target starts at zero.
    fn model_node_weights(&self, model_id: GltfModelAssetId, index: usize) -> Result<Option<&[f32]>> {
        Ok(node_morph(model_by_id(self, model_id)?, index)?.1)
    }

    /// Returns None for nodes outside this instance's scene or already despawned.
    fn model_node_entity(&self, entity: EntityId, index: usize) -> Result<Option<EntityId>> {
        let root = self.get_component::<GltfModelRootComponent>(entity)
            .context("Entity has no GltfModelRootComponent")?;
        let node = root.nodes.get(index).context("Model node index out of range")?;
        Ok(node.filter(|id| self.is_entity_registered(*id)))
    }

    /// Maps joint indices to model node indices in skin order.
    fn model_skin_joints(&self, model_id: GltfModelAssetId, skin_index: usize) -> Result<&[usize]> {
        Ok(&model_by_id(self, model_id)?.skins.get(skin_index)
            .context("Model skin index out of range")?.joints)
    }

    /// Returns the number of animations in the entity's model.
    fn animation_count(&self, entity: EntityId) -> Result<usize> {
        Ok(model(self, entity)?.animations.len())
    }

    /// Borrows the glTF name; unnamed animations return None.
    fn animation_name(&self, entity: EntityId, animation_index: usize) -> Result<Option<&str>> {
        Ok(model(self, entity)?.animations.get(animation_index)
            .context("Animation index out of range")?.name.as_deref())
    }

    /// Starts at zero, preserving speed and looping settings.
    fn play_animation(&mut self, entity: EntityId, animation_index: usize) -> Result<()> {
        self.crossfade_animation(entity, animation_index, 0.0)
    }

    /// Plays a registered clip on the instantiated nodes of a glTF root.
    fn play_registered_animation(&mut self, entity: EntityId, id: AnimationAssetId) -> Result<()> {
        self.crossfade_registered_animation(entity, id, 0.0)
    }

    /// Uses the first matching glTF animation name.
    fn play_animation_by_name(&mut self, entity: EntityId, name: &str) -> Result<()> {
        self.crossfade_animation_by_name(entity, name, 0.0)
    }

    /// Fades to a model clip over `duration` seconds. Zero or no player starts immediately.
    /// Interrupting a fade uses its current destination as the new source.
    fn crossfade_animation(&mut self, entity: EntityId, animation_index: usize, duration: f32) -> Result<()> {
        ensure!(model(self, entity)?.animations.get(animation_index).is_some(),
            "Animation index out of range: {animation_index}");
        start_animation(self, entity, AnimationSource::Model(animation_index), duration)
    }

    /// Fades to the first matching glTF animation name.
    fn crossfade_animation_by_name(&mut self, entity: EntityId, name: &str, duration: f32) -> Result<()> {
        let index = model(self, entity)?.animations.iter()
            .position(|animation| animation.name.as_deref() == Some(name))
            .with_context(|| format!("Animation not found: {name}"))?;
        self.crossfade_animation(entity, index, duration)
    }

    /// Fades to a registered clip using the same timing as `crossfade_animation`.
    fn crossfade_registered_animation(&mut self, entity: EntityId, id: AnimationAssetId, duration: f32) -> Result<()> {
        start_animation(self, entity, AnimationSource::Registered(id), duration)
    }

    fn pause_animation(&mut self, entity: EntityId) -> Result<()> {
        player_mut(self, entity)?.playback.playing = false;
        Ok(())
    }

    fn resume_animation(&mut self, entity: EntityId) -> Result<()> {
        player_mut(self, entity)?.playback.playing = true;
        Ok(())
    }

    /// Seeks within [0, duration] without changing the playing state.
    fn set_animation_time(&mut self, entity: EntityId, time: f32) -> Result<()> {
        let animation = current_animation(self, entity)?;
        ensure!(time.is_finite() && time >= 0.0 && time <= animation.duration,
            "Animation time must be within [0, {}]", animation.duration);
        player_mut(self, entity)?.playback.time = time;
        Ok(())
    }

    /// Negative speed plays backwards; zero holds the current time.
    fn set_animation_speed(&mut self, entity: EntityId, speed: f32) -> Result<()> {
        ensure!(speed.is_finite(), "Animation speed must be finite");
        player_mut(self, entity)?.playback.speed = speed;
        Ok(())
    }

    fn set_animation_looping(&mut self, entity: EntityId, looping: bool) -> Result<()> {
        player_mut(self, entity)?.playback.looping = looping;
        Ok(())
    }
}

pub(super) fn validate_targets(api: &(impl EntityApi + ?Sized), entity: EntityId, source: AnimationSource) -> Result<()> {
    let root = api.get_component::<GltfModelRootComponent>(entity)
        .ok_or_else(|| anyhow::anyhow!("Entity has no GltfModelRootComponent"))?;
    let clip = api.resources().resolve_animation(root.model_id, source)?;
    for track in &clip.tracks {
        let node = root.nodes.get(track.node).copied().flatten()
            .ok_or_else(|| anyhow::anyhow!("Animation node {} is not instantiated", track.node))?;
        if let AnimationValues::Weights { target_count, .. } = &track.values {
            let count = api.get_component::<MorphComponent>(node).map(|m| m.weights.len());
            ensure!(count == Some(*target_count), "Morph target mismatch on node {}", track.node);
        } else {
            ensure!(api.has_component::<NodeTransformComponent>(node),
                "Missing node transform on node {}", track.node);
        }
    }
    Ok(())
}

fn start_animation(
    api: &mut (impl EntityApi + ?Sized),
    entity: EntityId,
    source: AnimationSource,
    duration: f32,
) -> Result<()> {
    ensure!(duration.is_finite() && duration >= 0.0, "Invalid transition duration");
    let current = api.get_component::<AnimationPlayerComponent>(entity);
    let mut playback = current.map(|p| p.playback.clone()).unwrap_or_default();
    let transition = current.filter(|_| duration > 0.0).map(|p| AnimationTransition {
        from: p.playback.clone(),
        elapsed: 0.0,
        duration,
    });
    playback.source = source;
    playback.time = 0.0;
    playback.playing = true;
    api.add_component(entity, AnimationPlayerComponent { playback, transition })
}

fn model<A: AnimationApi + ?Sized>(api: &A, entity: EntityId) -> Result<&GltfModel> {
    let root = api.get_component::<GltfModelRootComponent>(entity)
        .context("Entity has no GltfModelRootComponent")?;
    model_by_id(api, root.model_id)
}

fn model_by_id(api: &(impl AssetApi + ?Sized), id: GltfModelAssetId) -> Result<&GltfModel> {
    Ok(&api.resources().gltf_model_asset(id)
        .context("Animation model asset not found")?.source)
}

fn node_morph(model: &GltfModel, index: usize) -> Result<(usize, Option<&[f32]>)> {
    let node = model.nodes.get(index).context("Model node index out of range")?;
    let Some(mesh_index) = node.mesh else { return Ok((0, None)) };
    let mesh = model.meshes.get(mesh_index).context("Invalid glTF mesh index")?;
    let count = mesh.primitives.first().map_or(0, |p| p.targets.len());
    if count == 0 {
        return Ok((0, None));
    }
    let weights = node.weights.as_deref().or(mesh.weights.as_deref());
    if let Some(weights) = weights {
        ensure!(weights.len() == count, "Morph weight count must match target count");
    }
    Ok((count, weights))
}

fn model_node(api: &(impl AssetApi + ?Sized), id: GltfModelAssetId, index: usize) -> Result<&ModelNode> {
    model_by_id(api, id)?.nodes.get(index).context("Model node index out of range")
}

fn current_animation<A: AnimationApi + ?Sized>(api: &A, entity: EntityId) -> Result<&crate::ModelAnimation> {
    let player = api.get_component::<AnimationPlayerComponent>(entity)
        .context("Entity has no AnimationPlayerComponent")?;
    let root = api.get_component::<GltfModelRootComponent>(entity)
        .context("Entity has no GltfModelRootComponent")?;
    AssetApi::resources(api).resolve_animation(root.model_id, player.source())
}

fn player_mut<A: AnimationApi + ?Sized>(api: &mut A, entity: EntityId) -> Result<&mut AnimationPlayerComponent> {
    current_animation(api, entity)?;
    api.world_mut().get_component_mut::<AnimationPlayerComponent>(entity)
        .context("Entity has no AnimationPlayerComponent")
}

impl AnimationApi for crate::SceneContext<'_> {}
impl AnimationApi for crate::UpdateContext<'_> {}
impl AnimationApi for crate::CommandContext<'_> {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Input, Resources, SceneContext, SceneId, Scheduler, Time, World};
    use kani_volcano_animation::ModelAnimation;

    #[test]
    fn morph_queries_use_node_then_mesh_then_implicit_zero_weights() {
        use kani_volcano_animation::{ModelMesh, ModelPrimitive};
        let mut resources = Resources::default();
        let mesh = |weights| ModelMesh {
            weights,
            primitives: vec![ModelPrimitive {
                targets: vec![Default::default(), Default::default()],
                ..Default::default()
            }],
            ..Default::default()
        };
        let id = resources.insert_gltf_model_asset(GltfModel {
            nodes: vec![
                ModelNode { mesh: Some(0), weights: Some(vec![1.0, 0.0]), ..Default::default() },
                ModelNode { mesh: Some(0), ..Default::default() },
                ModelNode { mesh: Some(1), ..Default::default() },
                ModelNode::default(),
            ],
            meshes: vec![mesh(Some(vec![0.0, 1.0])), mesh(None)],
            ..Default::default()
        }, vec![], vec![], vec![], false).unwrap();
        let mut world = World::default();
        let mut scheduler = Scheduler::default();
        let input = Input::default();
        let time = Time::default();
        let ctx = SceneContext::new(SceneId(1), &mut world, &input, &time, &mut resources, &mut scheduler);
        assert_eq!(ctx.model_node_weights(id, 0).unwrap().unwrap(), &[1.0, 0.0]);
        assert_eq!(ctx.model_node_weights(id, 1).unwrap().unwrap(), &[0.0, 1.0]);
        assert_eq!(ctx.model_node_morph_target_count(id, 2).unwrap(), 2);
        assert_eq!(ctx.model_node_weights(id, 2).unwrap(), None);
        assert_eq!(ctx.model_node_morph_target_count(id, 3).unwrap(), 0);
        assert_eq!(ctx.model_node_weights(id, 3).unwrap(), None);
        assert!(ctx.model_node_weights(id, 4).is_err());
    }

    #[test]
    fn node_queries_distinguish_model_data_from_live_entities() {
        use kani_volcano_animation::{ModelSkin, NodeTransform};
        let mut world = World::default();
        let mut resources = Resources::default();
        let mut scheduler = Scheduler::default();
        let input = Input::default();
        let time = Time::default();
        let id = resources.insert_gltf_model_asset(GltfModel {
            nodes: vec![
                ModelNode { children: vec![1], ..Default::default() },
                ModelNode {
                    name: Some("Arm".into()),
                    transform: NodeTransform::Trs {
                        translation: [2.0, 0.0, 0.0], rotation: [0.0, 0.0, 0.0, 1.0], scale: [1.0; 3],
                    },
                    ..Default::default()
                },
                ModelNode { name: Some("Arm".into()), ..Default::default() },
            ],
            skins: vec![ModelSkin { joints: vec![1, 0], ..Default::default() }],
            ..Default::default()
        }, vec![], vec![], vec![], false).unwrap();
        let mut ctx = SceneContext::new(SceneId(1), &mut world, &input, &time, &mut resources, &mut scheduler);
        assert_eq!(ctx.model_node_count(id).unwrap(), 3);
        assert_eq!(ctx.model_node_name(id, 0).unwrap(), None);
        assert_eq!(ctx.model_node_name(id, 1).unwrap(), Some("Arm"));
        assert_eq!(ctx.model_node_index(id, "Arm").unwrap(), 1);
        assert!(ctx.model_node_index(id, "missing").is_err());
        assert_eq!(ctx.model_node_children(id, 0).unwrap(), &[1]);
        assert_eq!(ctx.model_skin_joints(id, 0).unwrap(), &[1, 0]);
        assert!(ctx.model_skin_joints(id, 1).is_err());
        assert!(ctx.model_node_transform(id, 3).is_err());
        let root = ctx.spawn();
        let arm = ctx.spawn();
        ctx.add_component(arm, NodeTransformComponent::default()).unwrap();
        ctx.add_component(root, GltfModelRootComponent::new(id, vec![None, Some(arm), None])).unwrap();
        assert_eq!(ctx.model_node_transform(id, 1).unwrap().translation.x, 2.0);
        assert_eq!(ctx.model_node_entity(root, 1).unwrap(), Some(arm));
        assert_eq!(ctx.model_node_entity(root, 2).unwrap(), None);
        assert!(ctx.model_node_entity(root, 3).is_err());
        assert!(ctx.model_node_entity(arm, 1).is_err());
        ctx.despawn(arm);
        assert_eq!(ctx.model_node_entity(root, 1).unwrap(), None);
    }

    #[test]
    fn registered_playback_transfers_ownership_only_after_validation() {
        let mut world = World::default();
        let mut resources = Resources::default();
        let mut scheduler = Scheduler::default();
        let input = Input::default();
        let time = Time::default();
        let model = resources.insert_gltf_model_asset(GltfModel {
            animations: vec![ModelAnimation::default()], ..Default::default()
        }, vec![], vec![], vec![], false).unwrap();
        let mut ctx = SceneContext::new(SceneId(1), &mut world, &input, &time,
            &mut resources, &mut scheduler);
        let root = ctx.spawn();
        let node = ctx.spawn();
        ctx.add_component(node, NodeTransformComponent::default()).unwrap();
        ctx.add_component(root, GltfModelRootComponent::new(model, vec![Some(node)])).unwrap();
        let clip = |values| ModelAnimation {
            tracks: vec![crate::AnimationTrack { time: vec![1.0], values, ..Default::default() }],
            ..Default::default()
        };
        let attack = ctx.register_animation("attack", clip(AnimationValues::Translation(vec![[0.0; 3]]))).unwrap();
        let morph = ctx.register_animation("morph", clip(AnimationValues::Weights {
            target_count: 2, values: vec![0.5, 0.5],
        })).unwrap();
        assert!(ctx.play_registered_animation(node, attack).is_err());
        ctx.play_registered_animation(root, attack).unwrap();
        ctx.set_animation_looping(root, false).unwrap();
        ctx.play_registered_animation(root, attack).unwrap();
        ctx.pause_animation(root).unwrap();
        ctx.set_animation_time(root, 0.5).unwrap();
        assert!(ctx.unload_animation(attack).is_err());
        ctx.add_component(node, MorphComponent { weights: vec![0.0] }).unwrap();
        assert!(ctx.play_registered_animation(root, morph).is_err());
        let player = ctx.get_component::<AnimationPlayerComponent>(root).unwrap();
        assert_eq!(player.source(), AnimationSource::Registered(attack));
        assert_eq!(player.time(), 0.5);
        assert!(!player.is_playing());
        ctx.add_component(node, MorphComponent { weights: vec![0.0; 2] }).unwrap();
        ctx.play_registered_animation(root, morph).unwrap();
        ctx.unload_animation(attack).unwrap();
        let player = ctx.get_component::<AnimationPlayerComponent>(root).unwrap();
        assert!(!player.is_looping() && player.is_playing());
        assert_eq!(player.time(), 0.0);
        ctx.play_animation(root, 0).unwrap();
        assert_eq!(AssetApi::resources(&ctx).animation_asset(morph).unwrap().ref_count, 0);
        ctx.play_registered_animation(root, morph).unwrap();
        assert!(ctx.remove_component::<AnimationPlayerComponent>(root));
        ctx.play_registered_animation(root, morph).unwrap();
        assert!(ctx.despawn(root));
        ctx.unload_animation(morph).unwrap();
    }

    #[test]
    fn transition_references_survive_failed_replacement_and_release_on_interruption() {
        use crate::component::{AnimationPlayback, AnimationTransition};
        let mut world = World::default();
        let mut resources = Resources::default();
        let mut scheduler = Scheduler::default();
        let input = Input::default();
        let time = Time::default();
        let model = resources.insert_gltf_model_asset(GltfModel {
            animations: vec![ModelAnimation::default()], ..Default::default()
        }, vec![], vec![], vec![], false).unwrap();
        let mut ctx = SceneContext::new(SceneId(1), &mut world, &input, &time,
            &mut resources, &mut scheduler);
        let root = ctx.spawn();
        let node = ctx.spawn();
        ctx.add_component(node, NodeTransformComponent::default()).unwrap();
        ctx.add_component(root, GltfModelRootComponent::new(model, vec![Some(node)])).unwrap();
        let clip = || ModelAnimation {
            tracks: vec![crate::AnimationTrack {
                time: vec![0.0], values: AnimationValues::Translation(vec![[0.0; 3]]),
                ..Default::default()
            }],
            ..Default::default()
        };
        let a = ctx.register_animation("a", clip()).unwrap();
        let b = ctx.register_animation("b", clip()).unwrap();
        let playback = |id| AnimationPlayback {
            source: AnimationSource::Registered(id), playing: true, ..Default::default()
        };
        let fade = |from, to| AnimationPlayerComponent {
            playback: playback(to),
            transition: Some(AnimationTransition { from: playback(from), elapsed: 0.0, duration: 1.0 }),
        };
        let counts = |ctx: &SceneContext<'_>| {
            [a, b].map(|id| AssetApi::resources(ctx).animation_asset(id).unwrap().ref_count)
        };

        ctx.crossfade_registered_animation(root, a, 0.5).unwrap();
        assert!(!ctx.get_component::<AnimationPlayerComponent>(root).unwrap().is_transitioning());
        ctx.crossfade_registered_animation(root, b, 0.5).unwrap();
        assert_eq!(counts(&ctx), [1, 1]);
        assert!(ctx.crossfade_registered_animation(root, AnimationAssetId(999), 0.5).is_err());
        assert!(ctx.add_component(root, fade(AnimationAssetId(999), a)).is_err());
        assert_eq!(counts(&ctx), [1, 1]);
        assert_eq!(ctx.get_component::<AnimationPlayerComponent>(root).unwrap().previous_source(),
            Some(AnimationSource::Registered(a)));

        ctx.play_registered_animation(root, b).unwrap();
        assert!(!ctx.get_component::<AnimationPlayerComponent>(root).unwrap().is_transitioning());
        assert_eq!(counts(&ctx), [0, 1]);
        ctx.add_component(root, fade(a, a)).unwrap();
        assert_eq!(counts(&ctx), [2, 0]);
        assert!(ctx.remove_component::<AnimationPlayerComponent>(root));
        assert_eq!(counts(&ctx), [0, 0]);
        ctx.crossfade_registered_animation(root, a, 0.5).unwrap();
        ctx.crossfade_registered_animation(root, b, 0.5).unwrap();
        ctx.crossfade_animation(root, 0, 0.25).unwrap();
        assert_eq!(counts(&ctx), [0, 1]);
        assert_eq!(ctx.get_component::<AnimationPlayerComponent>(root).unwrap().previous_source(),
            Some(AnimationSource::Registered(b)));
        ctx.play_animation(root, 0).unwrap();
        assert_eq!(counts(&ctx), [0, 0]);
        ctx.crossfade_registered_animation(root, a, 0.25).unwrap();
        assert_eq!(counts(&ctx), [1, 0]);
        ctx.crossfade_registered_animation(root, b, 0.25).unwrap();
        assert_eq!(counts(&ctx), [1, 1]);
        assert!(ctx.despawn(root));
        assert_eq!(counts(&ctx), [0, 0]);
    }

    #[test]
    fn crossfade_preserves_source_time_and_rejects_invalid_requests() {
        let mut world = World::default();
        let mut resources = Resources::default();
        let mut scheduler = Scheduler::default();
        let input = Input::default();
        let time = Time::default();
        let model = resources.insert_gltf_model_asset(GltfModel {
            animations: vec![
                ModelAnimation { duration: 2.0, ..Default::default() },
                ModelAnimation { name: Some("Walk".into()), ..Default::default() },
            ],
            ..Default::default()
        }, vec![], vec![], vec![], false).unwrap();
        let mut ctx = SceneContext::new(SceneId(1), &mut world, &input, &time,
            &mut resources, &mut scheduler);
        let root = ctx.spawn();
        ctx.add_component(root, GltfModelRootComponent::new(model, vec![])).unwrap();
        ctx.crossfade_animation(root, 0, 0.5).unwrap();
        assert!(!ctx.get_component::<AnimationPlayerComponent>(root).unwrap().is_transitioning());
        ctx.set_animation_time(root, 1.5).unwrap();
        ctx.set_animation_speed(root, 0.5).unwrap();
        ctx.set_animation_looping(root, false).unwrap();
        ctx.crossfade_animation_by_name(root, "Walk", 0.3).unwrap();
        for invalid in [-1.0, f32::INFINITY, f32::NAN] {
            assert!(ctx.crossfade_animation(root, 0, invalid).is_err());
        }
        assert!(ctx.crossfade_animation(root, 99, 0.5).is_err());
        assert!(ctx.crossfade_animation_by_name(root, "missing", 0.5).is_err());
        let player = ctx.get_component::<AnimationPlayerComponent>(root).unwrap();
        assert_eq!(player.source(), AnimationSource::Model(1));
        assert_eq!(player.previous_source(), Some(AnimationSource::Model(0)));
        assert_eq!(player.transition_progress(), Some(0.0));
        let transition = player.transition.as_ref().unwrap();
        assert_eq!(transition.from.time, 1.5);
        assert_eq!(transition.duration, 0.3);
        assert_eq!(player.time(), 0.0);
        assert_eq!(player.speed(), 0.5);
        assert!(player.is_playing() && !player.is_looping());
        ctx.crossfade_animation(root, 0, 0.0).unwrap();
        assert!(!ctx.get_component::<AnimationPlayerComponent>(root).unwrap().is_transitioning());
    }

    #[test]
    fn playback_controls_validate_and_preserve_state_on_errors() {
        let mut world = World::default();
        let mut resources = Resources::default();
        let mut scheduler = Scheduler::default();
        let input = Input::default();
        let time = Time::default();
        let id = resources.insert_gltf_model_asset(GltfModel {
            animations: vec![ModelAnimation::default(), ModelAnimation {
                name: Some("Walk".into()), duration: 2.0, ..Default::default()
            }], ..Default::default()
        }, vec![], vec![], vec![], false).unwrap();
        let mut context = SceneContext::new(SceneId(1), &mut world, &input, &time,
            &mut resources, &mut scheduler);
        let entity = context.spawn();
        assert!(context.animation_count(entity).is_err());
        assert!(context.animation_name(entity, 0).is_err());
        assert!(context.play_animation(entity, 0).is_err());
        context.add_component(entity, GltfModelRootComponent::new(id, vec![])).unwrap();
        assert_eq!(context.animation_count(entity).unwrap(), 2);
        assert_eq!(context.animation_name(entity, 0).unwrap(), None);
        assert_eq!(context.animation_name(entity, 1).unwrap(), Some("Walk"));
        assert!(context.animation_name(entity, 2).is_err());
        assert!(context.pause_animation(entity).is_err());
        assert!(context.play_animation(entity, 99).is_err());
        assert!(!context.has_component::<AnimationPlayerComponent>(entity));
        context.play_animation_by_name(entity, "Walk").unwrap();
        assert_eq!(context.get_component::<AnimationPlayerComponent>(entity).unwrap().source(), AnimationSource::Model(1));
        context.pause_animation(entity).unwrap();
        context.set_animation_time(entity, 1.5).unwrap();
        context.set_animation_speed(entity, -2.0).unwrap();
        context.set_animation_looping(entity, false).unwrap();
        assert!(context.play_animation_by_name(entity, "Missing").is_err());
        assert!(context.play_animation(entity, 99).is_err());
        for invalid in [-1.0, 3.0, f32::NAN, f32::INFINITY] {
            assert!(context.set_animation_time(entity, invalid).is_err());
        }
        assert!(context.set_animation_speed(entity, f32::NAN).is_err());
        let player = context.get_component::<AnimationPlayerComponent>(entity).unwrap();
        assert_eq!(player.time(), 1.5);
        assert_eq!(player.speed(), -2.0);
        assert!(!player.is_playing() && !player.is_looping());
        context.resume_animation(entity).unwrap();
        let player = context.get_component::<AnimationPlayerComponent>(entity).unwrap();
        assert!(player.is_playing());
        assert_eq!(player.time(), 1.5);
        context.play_animation(entity, 0).unwrap();
        let player = context.get_component::<AnimationPlayerComponent>(entity).unwrap();
        assert_eq!(player.time(), 0.0);
        assert_eq!(player.source(), AnimationSource::Model(0));
        assert_eq!(player.speed(), -2.0);
        assert!(player.is_playing() && !player.is_looping());
        context.remove_component::<GltfModelRootComponent>(entity);
        assert!(context.resume_animation(entity).is_err());
    }
}
