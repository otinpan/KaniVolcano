# Animation API

Plays glTF / GLB node animation (translation, rotation, and scale) and skeletal animation (skinning) through the same API. Available from `SceneContext`, `UpdateContext`, and `CommandContext`.

## Requirements

- Load the model first. For asynchronous loading, wait for completion.
- Target the root Entity returned by `spawn_gltf_model()`. It must have `GltfModelRootComponent` referencing a valid model asset.
- Register `AnimationSystem` in the Scene. API calls alone do not advance playback or update poses.
- Node and skeletal animation are supported. Morph targets and morph animation are not supported and produce a load error.
- Each instance plays one animation at a time. Blending and layers are not supported.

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

## Playback Controls

| API | Behavior |
|---|---|
| `play_animation(entity, index)` | Select by index and play from the start |
| `play_animation_by_name(entity, name)` | Play the first matching glTF animation name from the start |
| `pause_animation(entity)` | Pause at the current time |
| `resume_animation(entity)` | Resume from the current time |
| `set_animation_time(entity, time)` | Seek in seconds without changing the playing state |
| `set_animation_speed(entity, speed)` | `1.0` is normal speed, `0.0` holds time, negative values play backwards |
| `set_animation_looping(entity, looping)` | Enable or disable looping |

All return `Result<()>`. Controls other than starting playback require a player. Missing models or animations and invalid values return errors. Time must be finite and within `0..=duration`; speed must be finite.

Non-looping playback stops at the endpoint. Paused players still apply the pose at the selected time, so `set_animation_time()` can be used to inspect poses.

## Listing Animations and Reading State

```rust
for index in 0..context.animation_count(entity)? {
    let name = context.animation_name(entity, index)?;
    println!("{index}: {}", name.unwrap_or("(unnamed)"));
}

if let Some(player) = context.get_component::<AnimationPlayerComponent>(entity) {
    println!("index={}, time={}", player.animation_index(), player.time());
}
```

`animation_name()` returns `Result<Option<&str>>`: `None` for an unnamed animation, or an error for an invalid index. It does not copy the string.

The player exposes `animation_index()`, `time()`, `speed()`, `is_looping()`, and `is_playing()`. Internal state is private; use Animation API to change it.
