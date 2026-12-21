<h1 align="center">KaniVolcano</h1>

<p align="center">
  <strong>A Rust game engine for 2D and 3D games, built on Vulkan.</strong><br>
  Create animations at runtime, light a scene, and control gameplay through Rust systems.
</p>

<p align="center">
  <a href="engine/CHANGELOG.md"><strong>v0.8.6</strong></a> ·
  <a href="#quick-start">Quick start</a> ·
  <a href="engine/DIRECTIONS_ENG/GettingStarted.md">English</a> ·
  <a href="engine/DIRECTIONS_JPN/GettingStarted.md">日本語</a> ·
  <a href="LICENSE">MIT</a>
</p>

<table>
  <tr>
    <td width="50%"><img src="assets/animation_blending.gif" width="100%" alt="Two robots raise their arms. The left switches instantly and the right blends over one second."></td>
    <td width="50%"><img src="assets/custom_lights.gif" width="100%" alt="Colored spotlights sweep across a car and the floor."></td>
  </tr>
  <tr>
    <td valign="top">
      <strong><a href="engine/examples/basic_3d/src/edit_animation_scene.rs">Runtime animation</a></strong><br>
      Both robots share two clips authored in Rust. Watch the arms and faces switch instantly on the left and crossfade over one second on the right.
    </td>
    <td valign="top">
      <strong><a href="engine/examples/basic_3d/src/basic_field_scene.rs">Dynamic lighting</a></strong><br>
      Six moving spotlights paint the car and floor. Each light is an entity with a transform, color, intensity, and range.
    </td>
  </tr>
</table>

## Made with KaniVolcano

<table>
  <tr>
    <td width="52%"><img src="assets/PlanetPlanetPlanet.gif" width="100%" alt="PlanetPlanetPlanet gameplay showing a firefight above a curved planet with incoming projectiles and a live HUD."></td>
    <td valign="middle">
      <strong>PlanetPlanetPlanet</strong>
      <p>A shooter on a curved world. Dodge incoming fire, keep an eye on your ammo, and take aim at the Storm Core.</p>
      <p>The gameplay capture shows 3D action and a 2D HUD sharing the screen, from the reticle to the live health and ammo counters.</p>
    </td>
  </tr>
</table>

## Quick start

The [first scene](engine/crates/engine/examples/first_scene.rs) builds a twisting tower from eleven cuboids and lights it with two point lights. It uses no external models, textures, or fonts.

On **Windows**, install a Rust toolchain with Rust 2024 support and a Vulkan-capable graphics driver. From the repository root, run these commands in PowerShell.

```powershell
cd engine
cargo run --release -p kani-volcano-engine --example first_scene
```

Hold the right mouse button to look around. Move with **WASD** and use **↑ / ↓** to change height. To change the shape of the tower, try giving every layer the same rotation speed in `first_scene.rs`.

Debug builds also require the Vulkan validation layer `VK_LAYER_KHRONOS_validation`.

<details>
<summary><strong>Run the full showcase</strong> · requires additional assets</summary>

The [basic_3d example](engine/examples/basic_3d/src/main.rs) loads models, textures, audio, and fonts at startup. The `engine/assets/` directory is excluded from Git. Supply the files referenced in `load_assets()` and its helpers, and adjust the Windows font paths in `load_fonts()` for your machine.

From `engine/`, run `cargo run --release -p basic_3d`. The demo opens with the two robots shown above.

| Key | Action |
| --- | --- |
| Space | Switch motions between fades |
| P | Pause or resume both robots |
| L | Toggle the colored spotlights |
| 0 | Advance to the next scene |

</details>

## Animate a character in Rust

A clip can come from a glTF file or from keyframes you create while the game is running. Both use the same player. The robot demo shares one registered clip between two entities. The only difference is how each robot starts the clip.

```rust
// In the scene update, when switching to the next AnimationAssetId
ctx.play_registered_animation(demo.cut, next)?;
ctx.crossfade_registered_animation(demo.blend, next, 1.0)?;
```

[Build a clip from keyframes](engine/DIRECTIONS_ENG/API/Animation.md#creating-custom-animations) · [Explore crossfades](engine/DIRECTIONS_ENG/API/Animation.md#crossfading) · [Read the robot demo](engine/examples/basic_3d/src/edit_animation_scene.rs)

## Inside the engine

| Area | What you can do |
| --- | --- |
| [Scenes and ECS](engine/DIRECTIONS_ENG/Context.md) | Spawn entities, attach components, and run your own per-frame and fixed-step systems. |
| [Rendering](engine/DIRECTIONS_ENG/API/Object.md) | Draw primitives, OBJ and glTF/GLB models, skyboxes, 2D UI, and world-space text. |
| [Animation](engine/DIRECTIONS_ENG/API/Animation.md) | Animate nodes, skinned meshes, and morph targets. Blend poses and inspect playback state per instance. |
| [Lighting](engine/DIRECTIONS_ENG/API/Light.md) | Combine ambient, directional, point, and spot lights with physically based materials. |
| [Assets](engine/DIRECTIONS_ENG/API/AssetLoad.md) | Load assets asynchronously, share them across entities, and manage their lifetimes. |
| [Audio](engine/DIRECTIONS_ENG/API/Audio.md) | Place sound emitters in the world and route playback through audio buses. |
| [Jobs](engine/DIRECTIONS_ENG/API/Job.md) | Split work across a fiber-based job system and inspect worker activity in the thread profiler. |

<table>
  <tr>
    <td width="50%"><img src="assets/material.png" width="100%" alt="Spheres showing variations in metallic, roughness, texture, and emission."></td>
    <td width="50%"><img src="assets/job_system_profiler.png" width="100%" alt="Thread profiler timeline with work distributed across eight workers."></td>
  </tr>
  <tr>
    <td align="center"><a href="engine/examples/basic_3d/src/material_scene.rs">PBR material study</a></td>
    <td align="center"><a href="engine/crates/engine/src/system/job">Fiber scheduler and profiler</a></td>
  </tr>
</table>

## Documentation

| | English | 日本語 |
| --- | --- | --- |
| First project | [Getting started](engine/DIRECTIONS_ENG/GettingStarted.md) | [はじめに](engine/DIRECTIONS_JPN/GettingStarted.md) |
| Engine design | [How the engine works](engine/DIRECTIONS_ENG/AboutThisEngine.md) | [エンジンの仕組み](engine/DIRECTIONS_JPN/AboutThisEngine.md) |
| API reference | [Browse APIs](engine/DIRECTIONS_ENG/API) | [API一覧](engine/DIRECTIONS_JPN/API) |
| Data types | [Types and components](engine/DIRECTIONS_ENG/DataType.md) | [データ型](engine/DIRECTIONS_JPN/DataType.md) |

## Roadmap

- Gamepad input and local multiplayer controls
- CPU and GPU profiling to guide rendering optimizations
- Frustum culling and batched GPU uploads
- Physics systems and custom shader support

See the [changelog](engine/CHANGELOG.md) for shipped features.

## License

KaniVolcano is released under the [MIT License](LICENSE). Third-party assets shown in the demos retain their respective licenses.
