# Light API

Use `LightApi` from `SceneContext`, `UpdateContext`, or `CommandContext`. Each function creates a light Entity and returns `Result<EntityId>`. The engine updates lighting automatically.

Lights affect `Lit3D`, `Pbr3D`, and `SkinnedPbr3D`. `Mesh3D` is unlit.

| Function | Effect | Active limit |
|---|---|---|
| `spawn_point_light(position, light)` | Shines in all directions from a point | 8 |
| `spawn_spot_light(transform, light)` | Shines in a cone from a point | 8 |
| `spawn_directional_light(rotation, light)` | Lights the scene from a single direction | 1 |
| `spawn_ambient_light(light)` | Sets the ambient light for the scene | 1 |

For each type, the renderer uses the first eligible lights it collects up to the limit.

## Placing lights

In `Scene::on_enter()`, add a warm point light and a blue spotlight aimed straight down at the origin.

```rust
use cgmath::vec3;
use kani_volcano_engine::prelude::*;

context.spawn_ambient_light(AmbientLightComponent::default())?;
context.spawn_directional_light(vec3(0.0, 45.0, 0.0), DirectionalLightComponent::default())?;

context.spawn_point_light(
    vec3(0.0, 2.0, 1.0),
    PointLightComponent {
        color: vec3(1.0, 0.6, 0.3),
        intensity: 2.0,
        range: 6.0,
    },
)?;

let spot = context.spawn_spot_light(
    Transform {
        position: vec3(0.0, 0.0, 4.0),
        rotation: vec3(0.0, 90.0, 0.0),
        ..Default::default()
    },
    SpotLightComponent {
        color: vec3(0.3, 0.6, 1.0),
        intensity: 3.0,
        range: 10.0,
        inner_angle: 15.0,
        outer_angle: 25.0,
    },
)?;
```

- `color` is RGB. `intensity` multiplies the color.
- `range` is the distance the light reaches. Use a finite positive value.
- Spot and directional lights point along local +X. Set `rotation` in degrees. A 90-degree rotation around Y points the light along −Z. Parent transforms also apply.
- `inner_angle` and `outer_angle` are half-angles in degrees measured from the cone axis. Light fades between them. Use `0 <= inner_angle < outer_angle <= 180`.

## Updating and removing lights

Store the returned `EntityId` in your Scene or System for use in `update()`. Here, `spot` is the saved ID.

```rust
if let Some(light) = context.get_component_mut::<SpotLightComponent>(spot) {
    light.intensity = 5.0;
}
if let Some(t) = context.get_component_mut::<TransformComponent>(spot) {
    t.transform.position.x = 2.0;
}
```

- Read the settings with `context.get_component::<SpotLightComponent>(spot)`. Ambient lights have no `TransformComponent`.
- Set `VisibilityComponent.is_visible` to `false` to hide a light and `true` to show it again. Call `context.despawn(spot)` to remove it.
- When no ambient light is active, the engine uses `0.1` per RGB channel at intensity `1.0`. To disable ambient lighting completely, keep the ambient light visible and set its intensity to `0.0`.

The engine does not automatically attach a light to the camera. See the examples for [following the camera](../../examples/basic_3d/src/lighting.rs) and [moving several spotlights](../../examples/basic_3d/src/basic_field_scene.rs).
