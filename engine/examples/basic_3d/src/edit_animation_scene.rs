use crate::{ChangeSceneCommand, lighting::aim};
use anyhow::{Context, Result};
use cgmath::{Deg, Quaternion, Rotation3, vec2, vec3};
use kani_volcano_engine::prelude::*;
use winit::keyboard::KeyCode;

const MODEL: &str = "robot_expressive";
const SIDE: f32 = 2.8;
const FADE: f32 = 1.0;

#[derive(Default)]
pub struct EditAnimationScene {
    demo: Option<Demo>,
}

struct Demo {
    cut: EntityId,
    blend: EntityId,
    clips: [AnimationAssetId; 2],
    spots: [EntityId; 2],
    lights_on: bool,
}

impl Scene for EditAnimationScene {
    fn name(&self) -> String {
        "EditAnimationScene".into()
    }

    fn on_enter(&mut self, ctx: &mut SceneContext<'_>) -> Result<()> {
        crate::system::FpsSystem::install(ctx)?;
        ctx.set_msaa(Msaa::X2);
        let camera = ctx.spawn();
        ctx.add_component(
            camera,
            TransformComponent {
                transform: Transform {
                    position: vec3(12.2, 0.0, 3.6),
                    ..Default::default()
                },
            },
        )?;
        ctx.add_component(
            camera,
            CameraComponent {
                target: vec3(0.0, 0.0, 2.3),
                up: vec3(0.0, 0.0, 1.0),
                fov_y: 40.0,
                near: 0.1,
                far: 100.0,
                yaw: std::f32::consts::PI,
                pitch: -0.106,
            },
        )?;
        ctx.add_update_system("camera", CameraSystem);
        ctx.add_fixed_update_system("animation", AnimationSystem::default());

        let spots = stage(ctx)?;
        let guard = motion(ctx, false)?;
        let cheer = motion(ctx, true)?;
        let clips = [
            ctx.register_animation("robot_guard", guard)?,
            ctx.register_animation("robot_cheer", cheer)?,
        ];
        let mut robot = |y| -> Result<EntityId> {
            let id = ctx.spawn_gltf_model(
                MODEL,
                Transform {
                    position: vec3(0.0, y, 0.0),
                    rotation: vec3(90.0, 90.0, 0.0),
                    ..Default::default()
                },
                None,
            )?;
            ctx.play_registered_animation(id, clips[0])?;
            Ok(id)
        };
        self.demo = Some(Demo {
            cut: robot(-SIDE)?,
            blend: robot(SIDE)?,
            clips,
            spots,
            lights_on: true,
        });
        ctx.bind_input_command(
            KeyCode::Digit0,
            InputTrigger::Pressed,
            ChangeSceneCommand {
                next_scene: "Basic3dScene".into(),
            },
        );
        Ok(())
    }

    fn update(&mut self, ctx: &mut UpdateContext<'_>) -> Result<()> {
        let Some(demo) = &mut self.demo else { return Ok(()) };
        if ctx.key_pressed(KeyCode::KeyL) {
            demo.lights_on = !demo.lights_on;
            for id in demo.spots {
                if let Some(v) = ctx.get_component_mut::<VisibilityComponent>(id) {
                    v.is_visible = demo.lights_on;
                }
            }
        }

        let player = ctx
            .get_component::<AnimationPlayerComponent>(demo.blend)
            .context("Missing robot player")?;
        let playing = player.is_playing();
        let time = player.time();
        let cheering = player.source() == AnimationSource::Registered(demo.clips[1]);
        let fading = player.is_transitioning();
        if ctx.key_pressed(KeyCode::KeyP) {
            for id in [demo.cut, demo.blend] {
                if playing {
                    ctx.pause_animation(id)?;
                } else {
                    ctx.resume_animation(id)?;
                }
            }
        } else if playing && !fading && (time >= 3.0 || ctx.key_pressed(KeyCode::Space)) {
            // Both robots start the same clip on the same frame.
            let next = demo.clips[if cheering { 0 } else { 1 }];
            ctx.play_registered_animation(demo.cut, next)?;
            ctx.crossfade_registered_animation(demo.blend, next, FADE)?;
        }

        if demo.lights_on {
            let sweep = (time * std::f32::consts::TAU / 3.0).sin();
            for (id, side) in demo.spots.into_iter().zip([-1.0, 1.0]) {
                if let Some(t) = ctx.get_component_mut::<TransformComponent>(id) {
                    let target = vec3(0.0, side * (SIDE + 1.6 * sweep), 1.5);
                    t.transform.rotation = aim(target - t.transform.position);
                }
            }
        }
        Ok(())
    }

    fn on_exit(&mut self, ctx: &mut SceneContext<'_>) -> Result<()> {
        if let Some(demo) = self.demo.take() {
            for clip in demo.clips {
                ctx.unload_animation(clip)?;
            }
        }
        Ok(())
    }
}

// Same channels in both clips so the only difference between robots is the fade.
fn motion(ctx: &SceneContext<'_>, cheer: bool) -> Result<ModelAnimation> {
    let model = ctx.gltf_model_asset_id(MODEL)?;
    let time = vec![0.0, 0.5, 1.0, 1.5, 2.0, 2.5, 3.0, 3.5];
    let rotate = |name: &str, angles: [f32; 8]| -> Result<AnimationTrack> {
        let node = ctx.model_node_index(model, name)?;
        let rest = ctx.model_node_transform(model, node)?.rotation;
        let rotations = angles
            .into_iter()
            .map(|degrees| {
                let q = Quaternion::from_angle_z(Deg(degrees)) * rest;
                [q.v.x, q.v.y, q.v.z, q.s]
            })
            .collect();
        Ok(AnimationTrack {
            node,
            time: time.clone(),
            values: AnimationValues::Rotation(rotations),
            ..Default::default()
        })
    };
    let arms = if cheer {
        [110., 136., 98., 132., 110., 136., 110., 110.]
    } else {
        [8., 22., 8., 14., 8., 22., 8., 8.]
    };
    let tilt = if cheer {
        [0., 12., 0., -12., 0., 12., 0., 0.]
    } else {
        [0., -5., 0., 5., 0., -5., 0., 0.]
    };

    // "Head" names both a bone and its mesh. Only the mesh has facial targets.
    let head = ctx.model_node_index(model, "Head")?;
    let face = ctx
        .model_node_children(model, head)?
        .iter()
        .copied()
        .find(|&node| matches!(ctx.model_node_morph_target_count(model, node), Ok(3)))
        .context("Missing robot face targets")?;
    let expression = if cheer { [0.0, 1.0, 0.0] } else { [1.0, 0.0, 0.0] };
    Ok(ModelAnimation {
        tracks: vec![
            rotate("Shoulder.L", arms)?,
            rotate("Shoulder.R", arms.map(|angle| -angle))?,
            rotate("Abdomen", tilt)?,
            rotate("Neck", tilt.map(|angle| -1.5 * angle))?,
            AnimationTrack {
                node: face,
                time: vec![0.0],
                values: AnimationValues::Weights {
                    target_count: 3,
                    values: expression.to_vec(),
                },
                ..Default::default()
            },
        ],
        ..Default::default()
    })
}

fn stage(ctx: &mut SceneContext<'_>) -> Result<[EntityId; 2]> {
    ctx.spawn_rectangle_3d(
        vec3(0.0, 0.0, -0.03),
        22.0,
        22.0,
        vec3(0.0, -90.0, 0.0),
        vec3(0.24, 0.26, 0.32),
        1.0,
        None,
        PipelineKey::Lit3D,
    )?;
    ctx.spawn_ambient_light(AmbientLightComponent {
        intensity: 1.8,
        ..Default::default()
    })?;
    ctx.spawn_directional_light(
        aim(vec3(-1.0, 0.2, -0.7)),
        DirectionalLightComponent {
            intensity: 1.7,
            ..Default::default()
        },
    )?;

    let amber = vec3(1.0, 0.38, 0.07);
    let cyan = vec3(0.05, 0.8, 1.0);
    for (text, x, y, color) in [
        ("INSTANT", -0.59, -0.88, amber),
        ("CROSSFADE   /   1.0 s", 0.30, -0.88, cyan),
        (
            "SPACE   Switch       P   Pause       L   Spotlights       0   Exit",
            -0.58,
            0.84,
            vec3(1.0, 1.0, 1.0),
        ),
    ] {
        ctx.spawn_text_ui2d(
            "eng_font",
            text,
            22.0,
            26.0,
            vec2(x, y),
            vec2(1.0, 1.0),
            0.0,
            color,
            1.0,
        )?;
    }
    let mut spot = |y, color| {
        ctx.spawn_spot_light(
            Transform {
                position: vec3(3.5, y, 7.0),
                rotation: aim(vec3(-3.5, 0.0, -5.5)),
                ..Default::default()
            },
            SpotLightComponent {
                color,
                intensity: 8.0,
                range: 16.0,
                inner_angle: 12.0,
                outer_angle: 26.0,
            },
        )
    };
    Ok([spot(-SIDE, amber)?, spot(SIDE, cyan)?])
}
