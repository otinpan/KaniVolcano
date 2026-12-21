# Animation API

Plays glTF / GLB node animation (translation, rotation, and scale), skeletal animation (skinning), and morph animation through the same API. Available from `SceneContext`, `UpdateContext`, and `CommandContext`.

## Requirements

- Load the model first. For asynchronous loading, wait for completion.
- Target the root Entity returned by `spawn_gltf_model()`. It must have `GltfModelRootComponent` referencing a valid model asset.
- Register `AnimationSystem` in the Scene. API calls alone do not advance playback or update poses.
- STEP, LINEAR, and CUBICSPLINE interpolation are supported.
- Each instance evaluates one clip during normal playback and up to two during a crossfade. Animation layers are not supported.

## Loading and Playback

```rust
// During App setup
unsafe {
    app.load_gltf_model("animated_box", "assets/models/box_animated.glb", false)?;
}
```

```rust
use kani_volcano_engine::prelude::*;

// Inside Scene::on_enter
context.add_fixed_update_system("animation", AnimationSystem::default());
let entity = context.spawn_gltf_model("animated_box", Transform::default(), None)?;

if context.animation_count(entity)? > 0 {
    context.play_animation(entity, 0)?;
}
```

`play_animation()` adds `AnimationPlayerComponent` if needed and starts the selected animation at time zero. It preserves an existing player's speed and looping settings. Defaults are speed `1.0` and looping enabled.

`AnimationSystem` updates node poses, and `TransformSystem` applies the parent hierarchy before rendering. Do not register the same system for both regular and fixed updates.

For skinned models, the engine runs `SkinningSystem` to update vertex deformation matrices; no manual registration is needed. Multiple instances of the same model have independent playback state controlled through their root Entities.

## Morph Animation

Morph targets apply position, normal, and tangent deltas to vertices according to their weights. They can also be combined with skeletal animation.

After loading the model and registering `AnimationSystem`, use the same playback API. The selected animation must contain a track that updates the target node's weights.

```rust
let entity = context.spawn_gltf_model("morph_model", Transform::default(), None)?;
context.play_animation(entity, 0)?;
```

- Initial weights use node weights first, then mesh weights, or zero if neither is specified. Initial weights affect rendering even without an animation.
- `AnimationSystem` updates each instance's weights. No separate morph system needs to be registered.
- Missing normal or tangent target deltas are treated as zero. These deltas are not generated automatically to match the deformation.

## Inspecting a Model

Use the asset ID from `gltf_model_asset_id()` for `model` and the instance’s root Entity for `entity`. Each method returns a `Result`.

| API | Returned value |
|---|---|
| `model_node_count(model)` | Total number of nodes in the model |
| `model_node_name(model, index)` | Node name, or `None` for an unnamed node |
| `model_node_index(model, name)` | Index of the first exact match, or an error if none match |
| `model_node_transform(model, index)` | Initial local pose as a `NodeTransformComponent` |
| `model_node_children(model, index)` | Direct child node indices as `&[usize]` |
| `model_skin_joints(model, skin_index)` | Node indices in the skin’s joint order as `&[usize]` |
| `model_node_morph_target_count(model, index)` | Number of morph targets, or zero if there are none |
| `model_node_weights(model, index)` | Initial weights as `Option<&[f32]>`. Returns `None` if neither the node nor the mesh specifies weights |
| `model_node_entity(entity, index)` | Entity ID for this node, or `None` if it was never spawned or has been despawned. An invalid index returns an error |

To read the current pose, get the `NodeTransformComponent` of the Entity returned by `model_node_entity()`.

## Playback Controls

| API | Behavior |
|---|---|
| `play_animation(entity, index)` | Play an embedded glTF animation by index from the start |
| `play_animation_by_name(entity, name)` | Play the first matching glTF animation name from the start |
| `play_registered_animation(entity, id)` | Play a custom clip by `AnimationAssetId` from the start |
| `pause_animation(entity)` | Pause at the current time |
| `resume_animation(entity)` | Resume from the current time |
| `set_animation_time(entity, time)` | Seek in seconds without changing the playing state |
| `set_animation_speed(entity, speed)` | `1.0` is normal speed, `0.0` holds time, negative values play backwards |
| `set_animation_looping(entity, looping)` | Enable or disable looping |

All return `Result<()>`. Controls other than starting playback require a player. Missing models or animations and invalid values return errors. Time must be finite and within `0..=duration`; speed must be finite.

Non-looping playback stops at the endpoint. Paused players still apply the pose at the selected time, so `set_animation_time()` can be used to inspect poses.

## Crossfading

Fade from the current clip to another clip. You can mix embedded glTF animations and registered clips.

| API | Destination |
|---|---|
| `crossfade_animation(entity, index, duration)` | Embedded clip by index |
| `crossfade_animation_by_name(entity, name, duration)` | First matching embedded clip by name |
| `crossfade_registered_animation(entity, id, duration)` | Registered clip by `AnimationAssetId` |

For example, start the idle clip after spawning `robot_expressive.glb`, then fade into walking over 0.3 seconds when movement starts.

```rust
// Start playback in on_enter().
context.play_animation_by_name(entity, "Idle")?;
```

```rust
// Call once when movement starts.
context.crossfade_animation_by_name(entity, "Walking", 0.3)?;
```

- `duration` is the fade length in seconds. Use a finite, nonnegative value. Playback starts immediately if the duration is `0.0` or there is no player. Calling every frame restarts the fade.
- The destination starts at time zero and inherits speed and looping. Seeking and changes to speed or looping affect the destination. Use `pause_animation()` and `resume_animation()` to pause and resume both clips and the fade together.
- Tracks match by node and property. Translation, scale, and morph weights blend linearly. Rotations use spherical linear interpolation (SLERP). If only one clip animates a property, the other side uses the model’s initial value.
- An immediate `play_*` call cancels the fade. Starting another fade uses the previous destination as the new source, which can cause a visible jump.

### Robot Comparison Demo

Run `cargo run -p basic_3d --release` from the `engine` directory to open [EditAnimationScene](../../examples/basic_3d/src/edit_animation_scene.rs). Both robots switch between the custom clips `robot_guard` and `robot_cheer` every three seconds. Watch the arms and facial expressions change instantly on the left and over one second on the right.

```rust
// Both robots share the same AnimationAssetId.
context.play_registered_animation(left, next)?;
context.crossfade_registered_animation(right, next, 1.0)?;
```

Press `Space` to switch manually during playback between fades, `P` to pause or resume, `L` to toggle the spotlights, and `0` to return to Basic3dScene.

## Listing Animations and Reading State

`animation_count()` and `animation_name()` cover embedded glTF animations. Use `animation_assets()` from the [Asset API](Asset.md) to list registered clips.

```rust
for index in 0..context.animation_count(entity)? {
    let name = context.animation_name(entity, index)?;
    println!("{index}: {}", name.unwrap_or("(unnamed)"));
}

if let Some(player) = context.get_component::<AnimationPlayerComponent>(entity) {
    println!("source={:?}, time={}", player.source(), player.time());
}
```

`animation_name()` returns `Result<Option<&str>>`: `None` for an unnamed animation, or an error for an invalid index. It does not copy the string.

`source()` returns `AnimationSource::Model(index)` for an embedded clip or `AnimationSource::Registered(id)` for a custom clip. Read playback state with `time()`, `speed()`, `is_looping()`, and `is_playing()`.

During a fade, `source()` and `time()` describe the destination. Check `is_transitioning()` to see whether a fade is active. `previous_source()` returns the outgoing source and `transition_progress()` returns progress from `0.0` to `1.0`. Both return `None` outside a fade.

## Creating Custom Animations

This standalone example raises and lowers a character’s right arm and changes the shape of a sphere. Load the models under the following names during App setup.

```rust
unsafe {
    app.load_gltf_model("skeletal_model", "assets/models/cesium_man.glb", false)?;
    app.load_gltf_model("kick_sphere", "assets/models/morph_sphere.glb", false)?;
}
```

### 1. Find the target node

Run steps 1–5 in order inside the Scene’s `on_enter()`. Register `AnimationSystem` only once per Scene.

```rust
use kani_volcano_engine::prelude::*;
use cgmath::{vec3, Deg, Quaternion, Rotation3};

context.add_fixed_update_system("animation", AnimationSystem::default());
let model = context.gltf_model_asset_id("skeletal_model")?;
for index in 0..context.model_node_count(model)? {
    println!("{index}: {:?}", context.model_node_name(model, index)?);
}
```

### 2. Get the initial pose

Use the node’s index within the model for `AnimationTrack.node`. If several nodes share a name, use the list above to choose the correct index.

```rust
let arm = context.model_node_index(model, "Skeleton_arm_joint_R")?;
let start = context.model_node_transform(model, arm)?.rotation;
let end = start * Quaternion::from_angle_x(Deg(45.0));
```

### 3. Create keyframes

Rotate the right arm 45 degrees around its local X axis over half a second, then return it to its initial pose at one second. Each key stores the local pose relative to the parent node. Store quaternion components in `[x, y, z, w]` order.

```rust
let rotation = |q: Quaternion<f32>| [q.v.x, q.v.y, q.v.z, q.s];
let clip = ModelAnimation {
    tracks: vec![AnimationTrack {
        node: arm,
        time: vec![0.0, 0.5, 1.0],
        interpolation: Interpolation::Linear,
        values: AnimationValues::Rotation(vec![rotation(start), rotation(end), rotation(start)]),
    }],
    ..Default::default()
};
```

### 4. Register and play the clip

Registration sets `duration` to the latest key time across all tracks. Play the clip on the root Entity returned by `spawn_gltf_model()`.

```rust
let fighter = context.spawn_gltf_model("skeletal_model", Transform {
    rotation: vec3(90.0, 90.0, 0.0),
    ..Default::default()
}, None)?;
let arm_id = context.register_animation("arm_raise", clip)?;
context.play_registered_animation(fighter, arm_id)?;
context.set_animation_looping(fighter, false)?;
```

When you switch immediately with `play_registered_animation()`, properties without a track in the new clip keep their previous values. To reset the right arm, include its initial rotation in the next clip.

### 5. Animate morph targets

Apply the sphere’s two morph targets in sequence. For each key time, append the weights to `values` in target order. The first and last keys use the initial weights.

```rust
let sphere_model = context.gltf_model_asset_id("kick_sphere")?;
let node = context.model_node_index(sphere_model, "AnimatedMorphSphere")?;
let target_count = context.model_node_morph_target_count(sphere_model, node)?;
anyhow::ensure!(target_count == 2, "Expected two morph targets");
let rest = context.model_node_weights(sphere_model, node)?.unwrap_or(&[0.0, 0.0]);
let morph = ModelAnimation {
    tracks: vec![AnimationTrack {
        node,
        time: vec![0.0, 0.5, 1.0, 1.5],
        interpolation: Interpolation::Linear,
        values: AnimationValues::Weights {
            target_count,
            values: vec![rest[0], rest[1], 1.0, 0.0, 0.0, 1.0, rest[0], rest[1]],
        },
    }],
    ..Default::default()
};
let sphere = context.spawn_gltf_model("kick_sphere", Transform {
    position: vec3(0.0, 1.2, 0.8),
    scale: vec3(0.2, 0.2, 0.2),
    ..Default::default()
}, None)?;
let morph_id = context.register_animation("sphere_shape", morph)?;
context.play_registered_animation(sphere, morph_id)?;
```

Playback returns an error if the instance lacks a target node or the morph target count differs. When reusing a clip on another model, check that each node index still identifies the intended body part.

### 6. Unload the clips

Players keep their references after playback ends. Save the Entity and animation IDs in your Scene so you can run this cleanup later. The following code removes the players and unloads the clips while keeping both models in the Scene.

```rust
context.remove_component::<AnimationPlayerComponent>(fighter);
context.remove_component::<AnimationPlayerComponent>(sphere);
context.unload_animation(arm_id)?;
context.unload_animation(morph_id)?;
```

By default, the engine despawns Scene-owned Entities before calling `on_exit()`. If no other players reference the clips, you only need the two `unload_animation()` calls in `on_exit()`.
