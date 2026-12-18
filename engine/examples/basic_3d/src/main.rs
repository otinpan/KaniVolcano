#![allow(
    dead_code,
    unsafe_op_in_unsafe_fn,
    unused_variables,
    clippy::too_many_arguments,
    clippy::unnecessary_wraps
)]


use anyhow::Result;
use kani_volcano_engine::prelude::*;
use kani_volcano_engine::{App, EngineConfig, run};
use basic_3d::{
    Basic3dScene, AnimationScene, BasicFieldScene,AudioScene,
    ParallelCalculatorScene,MaterialScene, EditAnimationScene,
};
fn main() -> Result<()> {
    pretty_env_logger::init();

    run(
        EngineConfig {
            title: "Vulkan Tutorial (Rust)".to_string(),
            width: 1024,
            height: 768,
        },
        |app| {
            app.create_skybox(10.0)?;
            load_assets(app)?;
            app.add_scene(Basic3dScene::default())?;
            app.add_scene(BasicFieldScene::default())?;
            app.add_scene(AudioScene::default())?;
            app.add_scene(ParallelCalculatorScene::default())?;
            app.add_scene(MaterialScene::default())?;
            app.add_scene(AnimationScene::default())?;
            app.add_scene(EditAnimationScene::default())?;

            app.set_current_scene("EditAnimationScene")?;
            Ok(())
        },
    )
}

fn load_assets(app: &mut App) -> Result<()> {
    // load models
    unsafe {
        load_models(app)?;
        load_textures(app)?;
        load_skybox_textures(app)?;
        load_fonts(app)?;
        // audio
        app.load_audio("neko", "assets/sounds/sample_sound.mp3")?;
        app.load_audio("flog", "assets/sounds/sample_sound2.mp3")?;
    }

    Ok(())
}

unsafe fn load_models(app: &mut App) -> Result<()> {
    app.load_model(
        "viking_room",
        "assets/models/viking_room.obj",
        PipelineKey::Mesh3D,
        false,
    )?;
    app.load_model(
        "viking_room_debug_line",
        "assets/models/viking_room.obj",
        PipelineKey::DebugLine3D,
        false,
    )?;

    app.load_gltf_model(
        "teacup",
        "assets/models/teacup.glb",
        true,
    )?;

    app.load_gltf_model(
        "refrigerator",
        "assets/models/refrigerator.glb",
        true,
    )?;

    app.load_gltf_model(
        "car",
        "assets/models/car.glb",
        true,
    )?;

    app.load_model(
        "viking_room_lit3d",
        "assets/models/viking_room.obj",
        PipelineKey::Lit3D,
        false,
    )?;

    app.load_gltf_model(
        "animation_model",
        "assets/models/box_animated.glb",
        true,
    )?;

    app.load_gltf_model(
        "skeletal_model",
        "assets/models/cesium_man.glb",
        false, // Shared by AnimationScene and EditAnimationScene.
    )?;

    app.load_gltf_model(
        "fox",
        "assets/models/fox.glb",
        true,
    )?;
    app.load_gltf_model(
        "robot",
        "assets/models/robot.glb",
        true
    )?;

    // morph
    app.load_gltf_model(
        "morph_cube",
        "assets/models/morph_cube.glb",
        true,
    )?;
    // AnimationScene unloads and reloads its own sphere during the asset demo.
    app.load_gltf_model(
        "kick_sphere",
        "assets/models/morph_sphere.glb",
        false,
    )?;
    app.load_gltf_model(
        "morph_sphere",
        "assets/models/morph_sphere.glb",
        true,
    )?;
    Ok(())
}

unsafe fn load_fonts(app: &mut App) -> Result<()>{
    app.load_font("eng_font", r"C:\Windows\Fonts\arial.ttf")?;
    app.load_font("jpn_font", r"C:\Windows\Fonts\NotoSansJP-VF.ttf")?;
    Ok(())
}

unsafe fn load_textures(app: &mut App) -> Result<()> {
    app.load_texture("viking_room", "assets/textures/viking_room.png", false)?;
    app.load_texture_with_color_space("face", "assets/textures/texture.png", TextureColorSpace::Linear, false)?;
    app.load_texture("ghost", "assets/textures/ghost.png", false)?;
    app.load_texture("texture_ref_test", "assets/textures/ghost.png", true)?;
    app.load_texture("escapee", "assets/textures/escapee.png", false)?;

    Ok(())
}

unsafe fn load_skybox_textures(app: &mut App) -> Result<()> {
    app.load_skybox_texture(
        "escapee",
        [
            "assets/textures/escapee.png",
            "assets/textures/escapee.png",
            "assets/textures/escapee.png",
            "assets/textures/escapee.png",
            "assets/textures/escapee.png",
            "assets/textures/escapee.png",
        ],
    )?;
    app.load_skybox_texture(
        "ghost",
        [
            "assets/textures/ghost.png",
            "assets/textures/ghost.png",
            "assets/textures/ghost.png",
            "assets/textures/ghost.png",
            "assets/textures/ghost.png",
            "assets/textures/ghost.png",
        ],
    )?;

    Ok(())
}
