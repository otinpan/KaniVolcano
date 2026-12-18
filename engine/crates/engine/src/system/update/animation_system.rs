use anyhow::{Context, Result, ensure};
use cgmath::Quaternion;
use kani_volcano_animation::{AnimationValues, SampledValue, sample_track, sample_weights};

use super::{UpdateContext, UpdateSystem};
use crate::{AnimationPlayerComponent, AnimationSource, EntityId, GltfModelRootComponent,
    NodeTransformComponent, MorphComponent, GltfModelAssetId, Resources, TimeApi, World};

/// Updates local node poses. Run before TransformSystem.
#[derive(Default)]
pub struct AnimationSystem {
    // Reuse capacity between frames; never clone model data or node mappings.
    updates: Vec<(EntityId, SampledValue)>,
    // Resolve immutable tracks after releasing the player/root query borrow.
    morph_updates: Vec<(EntityId, GltfModelAssetId, AnimationSource, usize, f32)>,
}


impl UpdateSystem for AnimationSystem {
    fn update(&mut self, context: &mut UpdateContext<'_>) -> Result<()> {
        let delta = context.delta_seconds();
        self.update_world(context.world, context.resources, delta)
    }
}

impl AnimationSystem {
    fn update_world(&mut self, world: &mut World, resources: &Resources, delta: f32) -> Result<()> {
        self.updates.clear();
        self.morph_updates.clear();
        ensure!(delta.is_finite() && delta >= 0.0, "Invalid animation delta time");
        for (_, player, root) in world.query2_mut::<AnimationPlayerComponent, GltfModelRootComponent>() {
            let animation = resources.resolve_animation(root.model_id, player.source())?;
            let duration = animation.duration;
            ensure!(duration.is_finite() && duration >= 0.0, "Invalid animation duration");
            ensure!(player.playback.time.is_finite() && player.playback.speed.is_finite(), "Invalid animation playback state");
            let mut time = player.playback.time;
            let mut playing = player.playback.playing;
            if playing {
                time += delta * player.playback.speed;
                ensure!(time.is_finite(), "Animation time overflow");
                if duration == 0.0 {
                    time = 0.0;
                    playing = false;
                } else if player.playback.looping {
                    time = time.rem_euclid(duration);
                } else {
                    if (player.playback.speed > 0.0 && time >= duration)
                        || (player.playback.speed < 0.0 && time <= 0.0) {
                        playing = false;
                    }
                    time = time.clamp(0.0, duration);
                }
            }
            // Sample paused players too, allowing a pose to be displayed at a chosen time.
            for (track_index, track) in animation.tracks.iter().enumerate() {
                let node = root.nodes.get(track.node).context("Animation node index out of range")?;
                // Nodes outside the instantiated scene have no entity.
                if let Some(entity) = *node {
                    if matches!(track.values, AnimationValues::Weights { .. }) {
                        self.morph_updates.push((entity, root.model_id, player.source(), track_index, time));
                    } else {
                        self.updates.push((entity, sample_track(track, time)?));
                    }
                }
            }
            player.playback.time = time;
            player.playback.playing = playing;
        }
        for &(entity, model_id, source, track_index, time) in &self.morph_updates {
            if !world.contains(entity) { continue; }
            let morph = world.get_component_mut::<MorphComponent>(entity)
                .context("Animation target has no MorphComponent")?;
            let track = &resources.resolve_animation(model_id, source)?.tracks[track_index];
            sample_weights(track, time, &mut morph.weights)?;
        }
        for &(entity, value) in &self.updates {
            // A node may have been despawned independently of the model root.
            let Some(transform) = world.get_component_mut::<NodeTransformComponent>(entity) else {
                continue;
            };
            match value {
                SampledValue::Translation(value) => transform.translation = value.into(),
                SampledValue::Scale(value) => transform.scale = value.into(),
                SampledValue::Rotation([x, y, z, w]) => transform.rotation = Quaternion::new(w, x, y, z),
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kani_volcano_animation::{AnimationTrack, AnimationValues, GltfModel, ModelAnimation};

    fn setup() -> (World, Resources, EntityId, EntityId) {
        let mut resources = Resources::default();
        let model = resources.insert_gltf_model_asset(GltfModel {
            animations: vec![ModelAnimation {
                duration: 2.0,
                tracks: vec![
                    AnimationTrack { node: 0, time: vec![0.0, 1.0],
                        values: AnimationValues::Translation(vec![[0.0; 3], [2.0, 0.0, 0.0]]),
                        ..Default::default() },
                    AnimationTrack { node: 0, time: vec![0.0],
                        values: AnimationValues::Rotation(vec![[0.0, 0.0, 1.0, 0.0]]),
                        ..Default::default() },
                    AnimationTrack { node: 0, time: vec![0.0, 2.0],
                        values: AnimationValues::Scale(vec![[1.0; 3], [3.0; 3]]),
                        ..Default::default() },
                    AnimationTrack { node: 0, time: vec![0.0, 2.0],
                        values: AnimationValues::Weights { target_count: 2, values: vec![0.0, 1.0, 1.0, 0.0] },
                        ..Default::default() },
                    // Not part of the selected scene; no sampling is necessary.
                    AnimationTrack { node: 1, ..Default::default() },
                ],
                ..Default::default()
            }],
            ..Default::default()
        }, vec![], vec![], vec![], false).unwrap();
        let mut world = World::default();
        let root = world.spawn();
        let node = world.spawn();
        world.add_component(root, GltfModelRootComponent::new(model, vec![Some(node), None]));
        let mut player = AnimationPlayerComponent::default();
        player.playback.playing = true;
        world.add_component(root, player);
        world.add_component(node, NodeTransformComponent::default());
        world.add_component(node, MorphComponent { weights: vec![0.0; 2] });
        (world, resources, root, node)
    }

    #[test]
    fn registered_source_samples_its_own_pose_and_morph_tracks() {
        let (mut world, mut resources, root, node) = setup();
        let id = resources.register_animation("attack", ModelAnimation {
            tracks: vec![
                AnimationTrack { node: 0, time: vec![0.0, 1.0],
                    values: AnimationValues::Translation(vec![[0.0; 3], [8.0, 0.0, 0.0]]),
                    ..Default::default() },
                AnimationTrack { node: 0, time: vec![0.0],
                    values: AnimationValues::Weights { target_count: 2, values: vec![0.8, 0.2] },
                    ..Default::default() },
            ],
            ..Default::default()
        }).unwrap();
        world.get_component_mut::<AnimationPlayerComponent>(root).unwrap().playback.source =
            AnimationSource::Registered(id);
        AnimationSystem::default().update_world(&mut world, &resources, 0.5).unwrap();
        assert_eq!(world.get_component::<NodeTransformComponent>(node).unwrap().translation.x, 4.0);
        assert_eq!(world.get_component::<MorphComponent>(node).unwrap().weights, [0.8, 0.2]);
    }

    #[test]
    fn samples_trs_and_loops_at_clip_duration() {
        let (mut world, resources, root, node) = setup();
        let mut system = AnimationSystem::default();
        system.update_world(&mut world, &resources, 1.5).unwrap();
        let pose = world.get_component::<NodeTransformComponent>(node).unwrap();
        assert_eq!(pose.translation.x, 2.0); // Shorter track clamps rather than looping.
        assert_eq!(pose.scale.x, 2.5);
        assert_eq!(pose.rotation, Quaternion::new(0.0, 0.0, 0.0, 1.0));
        assert_eq!(world.get_component::<MorphComponent>(node).unwrap().weights, vec![0.75, 0.25]);
        system.update_world(&mut world, &resources, 1.0).unwrap();
        assert_eq!(world.get_component::<AnimationPlayerComponent>(root).unwrap().playback.time, 0.5);
        assert_eq!(world.get_component::<NodeTransformComponent>(node).unwrap().translation.x, 1.0);
        assert_eq!(world.get_component::<MorphComponent>(node).unwrap().weights, vec![0.25, 0.75]);
    }

    #[test]
    fn pause_reverse_and_stop() {
        let (mut world, resources, root, node) = setup();
        let mut system = AnimationSystem::default();
        let player = world.get_component_mut::<AnimationPlayerComponent>(root).unwrap();
        player.playback.time = 0.5;
        player.playback.playing = false;
        system.update_world(&mut world, &resources, 10.0).unwrap();
        assert_eq!(world.get_component::<MorphComponent>(node).unwrap().weights, vec![0.25, 0.75]);
        assert_eq!(world.get_component::<NodeTransformComponent>(node).unwrap().translation.x, 1.0);
        let player = world.get_component_mut::<AnimationPlayerComponent>(root).unwrap();
        player.playback.playing = true;
        player.playback.speed = -1.0;
        system.update_world(&mut world, &resources, 1.0).unwrap();
        assert_eq!(world.get_component::<AnimationPlayerComponent>(root).unwrap().playback.time, 1.5);
        world.get_component_mut::<AnimationPlayerComponent>(root).unwrap().playback.looping = false;
        system.update_world(&mut world, &resources, 2.0).unwrap();
        let player = world.get_component::<AnimationPlayerComponent>(root).unwrap();
        assert_eq!(player.playback.time, 0.0);
        assert!(!player.playback.playing);
        assert_eq!(world.get_component::<NodeTransformComponent>(node).unwrap().translation.x, 0.0);
        assert_eq!(world.get_component::<MorphComponent>(node).unwrap().weights, vec![0.0, 1.0]);
    }

    #[test]
    fn validates_index_and_ignores_players_without_roots() {
        let (mut world, resources, root, _) = setup();
        let orphan = world.spawn();
        world.add_component(orphan, AnimationPlayerComponent::default());
        let mut system = AnimationSystem::default();
        system.update_world(&mut world, &resources, 0.5).unwrap();
        assert_eq!(world.get_component::<AnimationPlayerComponent>(orphan).unwrap().playback.time, 0.0);
        world.get_component_mut::<AnimationPlayerComponent>(root).unwrap().playback.source = AnimationSource::Model(99);
        assert!(system.update_world(&mut world, &resources, 0.5).is_err());
    }
}
