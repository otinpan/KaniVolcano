# CHANGELOG
## ver0.1.0
2026/09/02
* relase demo version

## ver0.1.1
2026/09/05
### SceneCommandApi
Create `SceneCommandApi` to change scene from `UpdateContext` and `CommandContext`.  
example
```rust
pub struct ChangeSceneCommand {
    pub next_scene: String,
}

impl Command for ChangeSceneCommand {
    fn id(&self) -> String {
        format!("change_scene")
    }

    fn execute(&self, context: &mut CommandContext<'_>) -> Result<()> {
        context.set_current_scene(self.next_scene.as_str());
        Ok(())
    }
}
```

### Cuboid
Create `spawn_cuboid_3d()` in `ObjectApi`.

### `mesh_asset_id`
Create `mesh_asset_id()` in `EntityApi`. 

### Fixed Update System
Enable users register systems that are updated per fixed time step.

```rust
scene_context.add_fixed_update_system(name, system)
```

## ver0.2.0
### font
Users can use font in ver0.2.0
```rust
app.load_font("eng_font", r"C:\Windows\Fonts\arial.ttf")?;
```
```rust
let hello_world=context.spawn_text_ui2d(
    "eng_font", // font name
    "Hello\nWorld", // text
    100.0, // font size
    100.0, // line height
    vec2(0.0,0.0), // position
    vec2(1.0,2.0), // scale
    0.0, // rotation
    vec3(1.0,1.0,0.0), // color
    0.5, // alpha
);
```
```rust
let hello_world=context.spawn_text_3d(
    "eng_font", // font name
    "Hello\nWorld", // text
    100.0, // font size
    100.0, // line height
    vec3(-5.0,1.0,-1.0), // position
    vec3(0.01,0.01,0.01), // scale (to match world coordinate)
    vec3(0.0,0.0,0.0), // rotation
    vec3(1.0,1.0,1.0), // color
    0.5, // alpha
);
```

## ver0.2.1
Create `LoadAssetApi` which load assets using worker thread.
```rust
context.request_load_model(
    "viking_room_lit3d",
    "assets/models/viking_room.obj",
    PipelineKey::Lit3D,
    true,
);
```

## ver0.3.0
Create AudioSystem.
* Load audio
* Create bus
* Create emitter
* Play, Pause, Resume, Stop audio

By using emitters and buses, you can apply different panning and volume settings to the same audio source through separate signal paths.

## ver0.4.0
Create JobSystem
* Users can create jobs in systems
* Execute jobs in parallel using multiple threads
* Users can profile them

![](../assets/job_system_profiler.png)

## ver0.5.0
Create Debug Puase feature
* Users can pause/resume using TimeManagerApi
* Systems registerd in `add_fixed_update_system()` or commands  registerd in `bind_debubg_command()` can be affected.

## ver0.5.1
Fixed inconsistencies between vertex generation and index calculations in the sphere mesh.
* Corrected the loop ranges to prevent twisted geometry caused by incorrect vertex connections.
* Also standardized the sphere's coordinate system to Y-up.

## v0.5.2
Added a `DrawOrder` component that allows users to control the rendering order of UI elements using the `Ui2D` pipeline.

## v0.6.0
Change `Material` component.
```rust
pub struct Material {
    pub base_color: Vector4<f32>, // Base color (Supported)
    pub base_color_texture: Option<TextureHandle>, // Base color texture (Supported)

    // Surface properties
    pub metallic: f32, // Metallic factor (Supported)
    pub roughness: f32, // Surface roughness (Supported)
    pub metallic_roughness_texture: Option<TextureHandle>, // Per-pixel roughness (G) and metallic (B) values (Not supported)

    // Normal mapping (Not supported)
    pub normal_texture: Option<TextureHandle>, // Normal map for surface detail
    pub normal_scale: f32, // Normal map intensity

    // Emission
    pub emissive_color: Vector3<f32>, // Emissive color (Supported)
    pub emissive_strength: f32, // Emissive intensity multiplier (Supported)
    pub emissive_texture: Option<TextureHandle>, // Emissive texture (Not supported)

    // Ambient occlusion
    pub occlusion_strength: f32, // Controls the intensity of ambient occlusion (Not supported)

    // Transparency (Not supported)
    pub alpha_mode: AlphaMode, // Opaque, alpha masking, or alpha blending
    pub alpha_cutoff: f32, // Alpha threshold for Mask mode

    // Back-face rendering
    pub double_sided: bool, // Enables or disables back-face culling (Not supported)

    pub pipeline_key: PipelineKey,
}

pub enum AlphaMode {
    Opaque,
    Mask,
    Blend,
}
```
![](../assets/material.png)

## v0.6.1
Fixed text render system
* Reuse dedicated host-visible buffers for dynamic text updates, eliminating per-mesh GPU idle waits.
* Recycle text buffers only after all frames using them have completed, with bounded spare-buffer caching.
* Reuse freed mesh slots to prevent unbounded growth during repeated text updates.

## v0.7.0
Add `load_gltf_mode` loading glTF or glb and render them.
* You can load glTF or glb format from `load_gltf_model(name, path,auto_release)`.
* You can spawn gltf model using `context.spawn_gltf_model(name,Transform,Material)`
* `load_texture_with_color_space(name,path,color_space)` enable to load texture selecting color space.

## v0.7.1
Fixed job system crashes in optimized builds caused by reusing a previous worker’s TLS address after fiber migration. Prevented inlining of executor TLS access to ensure it is resolved on the current worker.

## v0.7.2
- Added reference counting and automatic release for texture assets.
- Unified asset reference management across spawning, despawning, material changes, and component replacement/removal.
- Added `unload_texture()`, `unload_mesh()`, and `unload_gltf_model()` for explicitly unloading unused assets.
- Changed `add_component()` to return `Result<()>` and `remove_component()` to return `bool`.
- Restricted mutable access to asset-owning components; use `set_material()` or `add_component()` instead.
- Updated Japanese and English API documentation.

## v0.7.3
- create `request_load_gltf_model()` ni AssetLode API to load gltf model asynchronously

## v0.7.4
* Rename Component structs to have `Component` suffix for clarity and consistency.

## v0.8.0
* Added glTF node animation playback with STEP, LINEAR, and CUBISPLINE interpolation.
* Added AnimationApi for playback by index or name, pause/resume, seeking, speed looping, and animation queries.
* Added an animation example scene and documentation.
* Skinning, morph animation, and animation blending are not supported yet.

## v0.8.1
* Added glTF / GLB skeletal animation using the existing Animation API, with independent playback per instance.
* Automatically select the skinned PBR pipeline and set up skinning components when spawning models.
* Generate flat normals for glTF meshes without normal attributes, preserving UVs and skin weights.
* Morph animation and animation blending remain unsupported.

## v0.8.2

* Fixed a crash when changing MSAA by preserving the skinning descriptor set layout during pipeline recreation. This also affected scenes without skinned models.
* Fixed transposed textures on rectangles by correcting the shared UV mapping. This affects both 2D and 3D rectangles, including mesh updates; existing rotation or reflection workarounds may need to be removed.

## v0.8.3
* Added glTF/GLB morph target animation support with STEP, LINEAR, and CUBICSPLINE interpolation.
* Supported position, normal and tangent morph details, including use with skeletal animation.

## v0.8.4
* Added `register_animation()` and `play_registered_animation()` to create and play custom node, skeletal, and morph animations at runtime.
* Added queries for model nodes, initial poses, skin joints, morph target counts, and initial weights.
* Registered clips survive model unloading. Use `unload_animation()` after all players release the clip. Paused and finished players still hold references.
* **Breaking change:** Replaced `AnimationPlayerComponent::animation_index()` with `source()`, which returns `AnimationSource::Model(index)` or `AnimationSource::Registered(id)`. Use the Animation API to change playback, as direct mutable access through the Entity API is now restricted.
* Added `EditAnimationScene` to `basic_3d` and custom animation tutorials in English and Japanese.

## v0.8.5
* Added `LightApi` to spawn and control lights as entities. Each scene can display up to 8 point lights, 8 spotlights, 1 directional light, and 1 ambient light at a time.
* **Lighting change.** Removed the built-in point lights, directional light, and camera spotlight. Existing scenes now receive only ambient light by default. Use `LightApi` to restore direct lighting.
* Updated `Lit3D`, `Pbr3D`, and `SkinnedPbr3D` shaders to skip lighting calculations outside each light’s range or cone and reuse normalized directions.
* Added camera-following and moving spotlight examples to `basic_3d` and documented the Light API in English and Japanese.

## v0.8.6
* Added `crossfade_animation()`, `crossfade_animation_by_name()`, and `crossfade_registered_animation()` to blend between embedded glTF and custom clips. Crossfades support node, skeletal, and morph animations.
* Added `is_transitioning()`, `transition_progress()`, and `previous_source()` to `AnimationPlayerComponent`.
* Players retain both clips during a crossfade and release the outgoing reference when the transition ends.
* Updated `EditAnimationScene` in `basic_3d` to compare instant switching and a one-second crossfade side by side using two robots. Added English and Japanese examples.
