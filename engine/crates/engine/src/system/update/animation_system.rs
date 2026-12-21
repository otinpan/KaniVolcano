use std::collections::HashMap;
use std::mem::{discriminant, Discriminant};

use anyhow::{Context, Result, ensure};
use cgmath::Quaternion;
use kani_volcano_animation::{
    AnimationTrack, AnimationValues, GltfModel, SampledValue, blend_value, blend_weights,
    sample_track, sample_weights,
};

use super::{UpdateContext, UpdateSystem};
use crate::component::{AnimationPlayback, AnimationTransition};
use crate::{AnimationPlayerComponent, AnimationSource, EntityId, GltfModelRootComponent,
    NodeTransformComponent, MorphComponent, GltfModelAssetId, Resources, TimeApi, World};

/// Updates local node poses. Run before TransformSystem.
#[derive(Default)]
pub struct AnimationSystem {
    updates: Vec<(EntityId, SampledValue)>,
    morph_updates: Vec<(EntityId, GltfModelAssetId, AnimationSource, usize, f32)>,
    // Reuse storage across players and frames. Only crossfades need these buffers.
    channels: HashMap<(usize, Discriminant<AnimationValues>), [Option<usize>; 2]>,
    morph_scratch: Vec<f32>,
    blended_weights: Vec<f32>,
    blended_ranges: Vec<(EntityId, std::ops::Range<usize>)>,
}

impl UpdateSystem for AnimationSystem {
    fn update(&mut self, context: &mut UpdateContext<'_>) -> Result<()> {
        let delta = context.delta_seconds();
        self.update_world(context.world, context.resources, delta)
    }
}

fn advance(playback: &mut AnimationPlayback, duration: f32, delta: f32) -> Result<()> {
    ensure!(duration.is_finite() && duration >= 0.0, "Invalid animation duration");
    ensure!(playback.time.is_finite() && playback.speed.is_finite(), "Invalid animation playback state");
    if !playback.playing {
        return Ok(());
    }
    let time = playback.time + delta * playback.speed;
    ensure!(time.is_finite(), "Animation time overflow");
    if duration == 0.0 {
        playback.time = 0.0;
        playback.playing = false;
    } else if playback.looping {
        playback.time = time.rem_euclid(duration);
    } else {
        if (playback.speed > 0.0 && time >= duration) || (playback.speed < 0.0 && time <= 0.0) {
            playback.playing = false;
        }
        playback.time = time.clamp(0.0, duration);
    }
    Ok(())
}

impl AnimationSystem {
    fn update_world(&mut self, world: &mut World, resources: &mut Resources, delta: f32) -> Result<()> {
        self.updates.clear();
        self.morph_updates.clear();
        self.blended_weights.clear();
        self.blended_ranges.clear();
        ensure!(delta.is_finite() && delta >= 0.0, "Invalid animation delta time");
        for (_, player, root) in world.query2_mut::<AnimationPlayerComponent, GltfModelRootComponent>() {
            if let Some(transition) = &mut player.transition {
                self.crossfade(root, resources, &mut player.playback, transition, delta)?;
                if transition.elapsed >= transition.duration {
                    if let AnimationSource::Registered(id) = transition.from.source {
                        resources.release_animation(id);
                    }
                    player.transition = None;
                }
                continue;
            }

            let animation = resources.resolve_animation(root.model_id, player.source())?;
            advance(&mut player.playback, animation.duration, delta)?;
            let time = player.time();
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
        }
        for &(entity, model_id, source, track_index, time) in &self.morph_updates {
            if !world.contains(entity) { continue; }
            let morph = world.get_component_mut::<MorphComponent>(entity)
                .context("Animation target has no MorphComponent")?;
            let track = &resources.resolve_animation(model_id, source)?.tracks[track_index];
            sample_weights(track, time, &mut morph.weights)?;
        }
        for (entity, range) in &self.blended_ranges {
            if !world.contains(*entity) { continue; }
            let morph = world.get_component_mut::<MorphComponent>(*entity)
                .context("Animation target has no MorphComponent")?;
            ensure!(morph.weights.len() == range.len(), "Morph weight count mismatch");
            morph.weights.copy_from_slice(&self.blended_weights[range.clone()]);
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

    fn crossfade(
        &mut self,
        root: &GltfModelRootComponent,
        resources: &Resources,
        to: &mut AnimationPlayback,
        transition: &mut AnimationTransition,
        delta: f32,
    ) -> Result<()> {
        let duration = transition.duration;
        ensure!(duration.is_finite() && duration > 0.0, "Invalid transition duration");
        let from = &mut transition.from;
        let a = resources.resolve_animation(root.model_id, from.source)?;
        let b = resources.resolve_animation(root.model_id, to.source)?;
        let model = &resources.gltf_model_asset(root.model_id).context("Missing model")?.source;

        // Update both playing time
        if to.playing {
            advance(from, a.duration, delta)?;
            advance(to, b.duration, delta)?;
            transition.elapsed = (transition.elapsed + delta).min(duration);
            // A short destination clip holds its last pose until the fade completes.
            to.playing |= transition.elapsed < duration;
        }
        let weight = transition.elapsed / duration;

        // Track order can differ, and either clip can omit a channel.
        self.channels.clear();
        for (side, clip) in [a, b].into_iter().enumerate() {
            for (index, track) in clip.tracks.iter().enumerate() {
                let key = (track.node, discriminant(&track.values));
                self.channels.entry(key).or_default()[side] = Some(index);
            }
        }
        for (&(node, _), &[left, right]) in &self.channels {
            let Some(entity) = *root.nodes.get(node).context("Animation node index out of range")? else {
                continue;
            };
            let left = left.map(|i| &a.tracks[i]);
            let right = right.map(|i| &b.tracks[i]);
            let track = left.or(right).context("Missing animation channel")?;
            if let AnimationValues::Weights { target_count, .. } = track.values {
                let start = self.blended_weights.len();
                self.blended_weights.resize(start + target_count, 0.0);
                self.morph_scratch.resize(target_count, 0.0);
                let output = &mut self.blended_weights[start..];
                sample_morph(model, node, left, from.time, &mut self.morph_scratch)?;
                sample_morph(model, node, right, to.time, output)?;
                blend_weights(&self.morph_scratch, output, weight)?;
                self.blended_ranges.push((entity, start..start + target_count));
            } else {
                let sample = |side: Option<&AnimationTrack>, time| {
                    if let Some(side) = side {
                        return sample_track(side, time);
                    }
                    let initial = &model.nodes.get(node).context("Missing animation node")?.transform;
                    let pose = crate::system::api::convert_node_transform(initial)?;
                    Ok(match track.values {
                        AnimationValues::Translation(_) => SampledValue::Translation(pose.translation.into()),
                        AnimationValues::Scale(_) => SampledValue::Scale(pose.scale.into()),
                        AnimationValues::Rotation(_) => {
                            let q = pose.rotation;
                            SampledValue::Rotation([q.v.x, q.v.y, q.v.z, q.s])
                        }
                        AnimationValues::Weights { .. } => unreachable!(),
                    })
                };
                let value = blend_value(sample(left, from.time)?, sample(right, to.time)?, weight)?;
                self.updates.push((entity, value));
            }
        }
        Ok(())
    }
}

fn sample_morph(
    model: &GltfModel, node: usize, track: Option<&AnimationTrack>, time: f32, output: &mut [f32],
) -> Result<()> {
    if let Some(track) = track {
        return sample_weights(track, time, output);
    }
    let node = model.nodes.get(node).context("Missing morph node")?;
    let mesh = node.mesh.and_then(|i| model.meshes.get(i));
    if let Some(weights) = node.weights.as_ref().or_else(|| mesh?.weights.as_ref()) {
        ensure!(weights.len() == output.len(), "Morph weight count mismatch");
        output.copy_from_slice(weights);
    } else {
        output.fill(0.0);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use kani_volcano_animation::{AnimationTrack, AnimationValues, GltfModel, ModelAnimation};

    fn setup() -> (World, Resources, EntityId, EntityId) {
        let mut resources = Resources::default();
        let model = resources.insert_gltf_model_asset(GltfModel {
            nodes: vec![kani_volcano_animation::ModelNode {
                weights: Some(vec![0.5, 0.25]),
                ..Default::default()
            }],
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
    fn crossfade_matches_channels_pauses_and_releases_the_source() {
        let (mut world, mut resources, root, node) = setup();
        let id = resources.register_animation("from", ModelAnimation {
            tracks: vec![
                AnimationTrack { time: vec![0.0],
                    values: AnimationValues::Weights { target_count: 2, values: vec![1.0, 0.0] },
                    ..Default::default() },
                AnimationTrack { time: vec![0.0, 1.0],
                    values: AnimationValues::Translation(vec![[0.0; 3], [8.0, 0.0, 0.0]]),
                    ..Default::default() },
            ],
            ..Default::default()
        }).unwrap();
        resources.retain_animation(id).unwrap();
        let player = world.get_component_mut::<AnimationPlayerComponent>(root).unwrap();
        player.transition = Some(AnimationTransition {
            from: AnimationPlayback {
                source: AnimationSource::Registered(id), playing: true, ..Default::default()
            },
            duration: 1.0, elapsed: 0.0,
        });
        let mut system = AnimationSystem::default();
        system.update_world(&mut world, &mut resources, 0.5).unwrap();
        let pose = world.get_component::<NodeTransformComponent>(node).unwrap();
        assert_eq!(pose.translation.x, 2.5);
        assert_eq!(pose.scale.x, 1.25);
        assert!((pose.rotation.s - 0.5_f32.sqrt()).abs() < 1e-5);
        assert_eq!(world.get_component::<MorphComponent>(node).unwrap().weights, [0.625, 0.375]);
        assert_eq!(resources.animation_asset(id).unwrap().ref_count, 1);

        world.get_component_mut::<AnimationPlayerComponent>(root).unwrap().playback.playing = false;
        system.update_world(&mut world, &mut resources, 1.0).unwrap();
        let player = world.get_component_mut::<AnimationPlayerComponent>(root).unwrap();
        assert_eq!(player.transition_progress(), Some(0.5));
        assert_eq!(player.transition.as_ref().unwrap().from.time, 0.5);
        assert_eq!(player.time(), 0.5);
        player.playback.playing = true;
        system.update_world(&mut world, &mut resources, 0.5).unwrap();
        assert!(!world.get_component::<AnimationPlayerComponent>(root).unwrap().is_transitioning());
        assert_eq!(world.get_component::<NodeTransformComponent>(node).unwrap().translation.x, 2.0);
        assert_eq!(resources.animation_asset(id).unwrap().ref_count, 0);
    }

    #[test]
    fn short_destination_holds_pose_and_missing_channels_return_to_defaults() {
        let (mut world, mut resources, root, node) = setup();
        let id = resources.register_animation("still", ModelAnimation {
            tracks: vec![AnimationTrack { time: vec![0.0],
                values: AnimationValues::Translation(vec![[3.0; 3]]), ..Default::default() }],
            ..Default::default()
        }).unwrap();
        resources.retain_animation(id).unwrap();
        let player = world.get_component_mut::<AnimationPlayerComponent>(root).unwrap();
        player.transition = Some(AnimationTransition {
            from: player.playback.clone(), duration: 1.0, elapsed: 0.0,
        });
        player.playback.source = AnimationSource::Registered(id);
        let mut system = AnimationSystem::default();
        system.update_world(&mut world, &mut resources, 0.5).unwrap();
        assert_eq!(world.get_component::<MorphComponent>(node).unwrap().weights, [0.375, 0.5]);
        system.update_world(&mut world, &mut resources, 0.6).unwrap();
        let player = world.get_component::<AnimationPlayerComponent>(root).unwrap();
        assert!(!player.is_transitioning() && !player.is_playing());
        let pose = world.get_component::<NodeTransformComponent>(node).unwrap();
        assert_eq!(pose.translation.x, 3.0);
        assert_eq!(pose.scale.x, 1.0);
        assert_eq!(world.get_component::<MorphComponent>(node).unwrap().weights, [0.5, 0.25]);
        assert_eq!(resources.animation_asset(id).unwrap().ref_count, 1);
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
        AnimationSystem::default().update_world(&mut world, &mut resources, 0.5).unwrap();
        assert_eq!(world.get_component::<NodeTransformComponent>(node).unwrap().translation.x, 4.0);
        assert_eq!(world.get_component::<MorphComponent>(node).unwrap().weights, [0.8, 0.2]);
    }

    #[test]
    fn samples_trs_and_loops_at_clip_duration() {
        let (mut world, mut resources, root, node) = setup();
        let mut system = AnimationSystem::default();
        system.update_world(&mut world, &mut resources, 1.5).unwrap();
        let pose = world.get_component::<NodeTransformComponent>(node).unwrap();
        assert_eq!(pose.translation.x, 2.0); // Shorter track clamps rather than looping.
        assert_eq!(pose.scale.x, 2.5);
        assert_eq!(pose.rotation, Quaternion::new(0.0, 0.0, 0.0, 1.0));
        assert_eq!(world.get_component::<MorphComponent>(node).unwrap().weights, vec![0.75, 0.25]);
        system.update_world(&mut world, &mut resources, 1.0).unwrap();
        assert_eq!(world.get_component::<AnimationPlayerComponent>(root).unwrap().playback.time, 0.5);
        assert_eq!(world.get_component::<NodeTransformComponent>(node).unwrap().translation.x, 1.0);
        assert_eq!(world.get_component::<MorphComponent>(node).unwrap().weights, vec![0.25, 0.75]);
    }

    #[test]
    fn pause_reverse_and_stop() {
        let (mut world, mut resources, root, node) = setup();
        let mut system = AnimationSystem::default();
        let player = world.get_component_mut::<AnimationPlayerComponent>(root).unwrap();
        player.playback.time = 0.5;
        player.playback.playing = false;
        system.update_world(&mut world, &mut resources, 10.0).unwrap();
        assert_eq!(world.get_component::<MorphComponent>(node).unwrap().weights, vec![0.25, 0.75]);
        assert_eq!(world.get_component::<NodeTransformComponent>(node).unwrap().translation.x, 1.0);
        let player = world.get_component_mut::<AnimationPlayerComponent>(root).unwrap();
        player.playback.playing = true;
        player.playback.speed = -1.0;
        system.update_world(&mut world, &mut resources, 1.0).unwrap();
        assert_eq!(world.get_component::<AnimationPlayerComponent>(root).unwrap().playback.time, 1.5);
        world.get_component_mut::<AnimationPlayerComponent>(root).unwrap().playback.looping = false;
        system.update_world(&mut world, &mut resources, 2.0).unwrap();
        let player = world.get_component::<AnimationPlayerComponent>(root).unwrap();
        assert_eq!(player.playback.time, 0.0);
        assert!(!player.playback.playing);
        assert_eq!(world.get_component::<NodeTransformComponent>(node).unwrap().translation.x, 0.0);
        assert_eq!(world.get_component::<MorphComponent>(node).unwrap().weights, vec![0.0, 1.0]);
    }

    #[test]
    fn validates_index_and_ignores_players_without_roots() {
        let (mut world, mut resources, root, _) = setup();
        let orphan = world.spawn();
        world.add_component(orphan, AnimationPlayerComponent::default());
        let mut system = AnimationSystem::default();
        system.update_world(&mut world, &mut resources, 0.5).unwrap();
        assert_eq!(world.get_component::<AnimationPlayerComponent>(orphan).unwrap().playback.time, 0.0);
        world.get_component_mut::<AnimationPlayerComponent>(root).unwrap().playback.source = AnimationSource::Model(99);
        assert!(system.update_world(&mut world, &mut resources, 0.5).is_err());
    }
}
