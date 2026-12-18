use anyhow::{Context, Result, ensure};
use kani_volcano_animation::GltfModel;
use crate::{AnimationValues, MorphComponent, NodeTransformComponent};
use crate::{AnimationAssetId, AnimationPlayerComponent, AnimationSource, AssetApi, EntityApi, EntityId, GltfModelRootComponent};

pub trait AnimationApi: EntityApi + AssetApi {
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
        ensure!(model(self, entity)?.animations.get(animation_index).is_some(),
            "Animation index out of range: {animation_index}");
        start_animation(self, entity, AnimationSource::Model(animation_index))
    }

    /// Plays a registered clip on the instantiated nodes of a glTF root.
    fn play_registered_animation(&mut self, entity: EntityId, id: AnimationAssetId) -> Result<()> {
        start_animation(self, entity, AnimationSource::Registered(id))
    }

    /// Uses the first matching glTF animation name.
    fn play_animation_by_name(&mut self, entity: EntityId, name: &str) -> Result<()> {
        let index = model(self, entity)?.animations.iter()
            .position(|animation| animation.name.as_deref() == Some(name))
            .with_context(|| format!("Animation not found: {name}"))?;
        self.play_animation(entity, index)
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

fn start_animation(api: &mut (impl EntityApi + ?Sized), entity: EntityId, source: AnimationSource) -> Result<()> {
    // Only copy playback state. add_component validates and transfers asset ownership.
    let mut player = api.get_component::<AnimationPlayerComponent>(entity).cloned().unwrap_or_default();
    player.playback.source = source;
    player.playback.time = 0.0;
    player.playback.playing = true;
    api.add_component(entity, player)
}

fn model<A: AnimationApi + ?Sized>(api: &A, entity: EntityId) -> Result<&GltfModel> {
    let root = api.get_component::<GltfModelRootComponent>(entity)
        .context("Entity has no GltfModelRootComponent")?;
    Ok(&AssetApi::resources(api).gltf_model_asset(root.model_id)
        .context("Animation model asset not found")?.source)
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
