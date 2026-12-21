use crate::ChangeSceneCommand;
use anyhow::Result;
use cgmath::{vec3, vec4, Deg, Quaternion, Rotation3};
use kani_volcano_engine::prelude::*;
use winit::keyboard::KeyCode;

// Space -> play created demo
// 1 -> play model animation
// 2 -> spawn another model
// 3 -> play demo x0.25
// 4 -> play sphere model animation
// p -> stop and resume
// h -> stop at collision
// b -> play reverse
// r -> load async
// u -> try unloading animation
// 1 -> space -> 3 -> b -> space -> p -> space -> 4
#[derive(Default)]
pub struct EditAnimationScene {
    demo: Option<Demo>,
    second: Option<EntityId>,
    loading: bool,
}

impl Scene for EditAnimationScene {
    fn name(&self) -> String {
        "EditAnimationScene".to_string()
    }

    fn on_enter(&mut self, context: &mut SceneContext<'_>) -> Result<()> {
        let camera = context.spawn();
        context.add_component(
            camera,
            TransformComponent {
                transform: Transform {
                    position: vec3(3.58, 0.14, 0.98),
                    ..Default::default()
                },
            },
        )?;
        context.add_component(
            camera,
            CameraComponent {
                up: vec3(0.0, 0.0, 1.0),
                target: vec3(0.0, 0.14, 0.98),
                fov_y: 45.0,
                near: 0.1,
                far: 100.0,
                yaw: std::f32::consts::PI,
                pitch: 0.0,
            },
        )?;
        context.add_update_system("camera", CameraSystem);
        crate::lighting::fixed_lights(context)?;
        context.add_fixed_update_system("animation", AnimationSystem::default());

        let fighter = context.spawn_gltf_model(
            "skeletal_model",
            Transform {
                position: vec3(0.0, -0.68, 0.0),
                rotation: vec3(90.0, 165.0, 0.0),
                ..Default::default()
            },
            None,
        )?;
        let sphere = context.spawn_gltf_model(
            "kick_sphere",
            Transform {
                position: vec3(0.0, 0.58, 1.0),
                scale: vec3(RADIUS, RADIUS, RADIUS),
                ..Default::default()
            },
            Some(Material {
                base_color: vec4(1.0, 0.22, 0.025, 1.0),
                emissive_color: vec3(0.25, 0.025, 0.0),
                roughness: 0.32,
                ..Default::default()
            }),
        )?;

        let kick = create_kick(context)?;
        let impact = create_impact(context)?;
        let kick = context.register_animation("cesium_kick", kick)?;
        let impact = context.register_animation("sphere_impact", impact)?;
        let demo = Demo {
            fighter,
            sphere,
            kick,
            impact,
        };
        demo.play(context, 1.0, 0.0)?;
        self.demo = Some(demo);
        context.bind_input_command(
            KeyCode::Digit0,
            InputTrigger::Pressed,
            ChangeSceneCommand {
                next_scene: "Basic3dScene".to_string(),
            },
        );
        println!(
            "Space: kick | 1: built-in walk | 2: toggle second fighter | R: reload second fighter"
        );
        println!("P: pause/resume | H: freeze at hit | 3: slow | 4: built-in morph | B: reverse | U: try unload | 0: exit");
        Ok(())
    }

    fn update(&mut self, ctx: &mut UpdateContext<'_>) -> Result<()> {
        let Some(demo) = &self.demo else {
            return Ok(());
        };
        // Reuse the same clip ID after the separate test model finishes loading.
        if self.loading && ctx.gltf_model_asset_id(TEST_MODEL).is_ok() {
            self.loading = false;
            self.second = Some(demo.spawn_second(ctx, TEST_MODEL)?);
            println!(
                "Loaded {:?} with existing clip {:?}",
                ctx.gltf_model_asset_id(TEST_MODEL)?,
                demo.kick
            );
        } else if ctx.key_pressed(KeyCode::KeyR) && !self.loading {
            if let Some(entity) = self.second.take() {
                ctx.despawn(entity);
            }
            // An earlier request may have completed while another scene was active.
            if ctx.gltf_model_asset_id(TEST_MODEL).is_err() {
                ctx.request_load_gltf_model(TEST_MODEL, "assets/models/cesium_man.glb", true);
            }
            self.loading = true;
            println!("Loading second fighter...");
            return Ok(());
        } else if ctx.key_pressed(KeyCode::Digit2) && !self.loading {
            if let Some(entity) = self.second.take() {
                ctx.despawn(entity);
            } else {
                self.second = Some(demo.spawn_second(ctx, "skeletal_model")?);
            }
        } else if ctx.key_pressed(KeyCode::Digit1) {
            ctx.play_animation(demo.fighter, 0)?;
            ctx.set_animation_speed(demo.fighter, 1.0)?;
            ctx.set_animation_looping(demo.fighter, true)?;
            ctx.pause_animation(demo.sphere)?;
            ctx.set_animation_time(demo.sphere, 0.0)?;
        } else if ctx.key_pressed(KeyCode::Space) {
            demo.play(ctx, 1.0, 0.0)?;
        } else if ctx.key_pressed(KeyCode::Digit3) {
            demo.play(ctx, 0.25, 0.0)?;
        } else if ctx.key_pressed(KeyCode::Digit4) {
            // The built-in clip only keys weights. Compare H -> 4 with Space -> 4.
            ctx.play_animation(demo.sphere, 0)?;
            ctx.set_animation_speed(demo.sphere, 1.0)?;
            ctx.set_animation_looping(demo.sphere, true)?;
        } else if ctx.key_pressed(KeyCode::KeyB) {
            demo.play(ctx, -1.0, END)?;
        } else if ctx.key_pressed(KeyCode::KeyH) {
            demo.play(ctx, 1.0, 0.66)?;
            ctx.pause_animation(demo.fighter)?;
            ctx.pause_animation(demo.sphere)?;
        } else if ctx.key_pressed(KeyCode::KeyP) {
            let Some(player) = ctx.get_component::<AnimationPlayerComponent>(demo.fighter) else {
                return Ok(());
            };
            let playing = player.is_playing();
            let registered = player.source() == AnimationSource::Registered(demo.kick);
            for entity in [demo.fighter, demo.sphere] {
                if entity == demo.sphere && !registered {
                    continue;
                }
                if playing {
                    ctx.pause_animation(entity)?;
                } else {
                    ctx.resume_animation(entity)?;
                }
            }
        } else if ctx.key_pressed(KeyCode::KeyU) {
            if ctx
                .get_component::<AnimationPlayerComponent>(demo.sphere)
                .is_some_and(|p| p.source() == AnimationSource::Registered(demo.impact))
            {
                match ctx.unload_animation(demo.impact) {
                    Err(error) => println!("Unload blocked as expected: {error}"),
                    Ok(()) => anyhow::bail!("In-use clip was unexpectedly unloaded"),
                }
            } else {
                println!("Press Space to select the registered impact clip first");
            }
        } else {
            return Ok(());
        }
        for (id, clip) in ctx.animation_assets() {
            if id == demo.kick || id == demo.impact {
                println!("{id:?} refs={}", clip.ref_count);
            }
        }
        for entity in [Some(demo.fighter), Some(demo.sphere), self.second]
            .into_iter()
            .flatten()
        {
            if let Some(p) = ctx.get_component::<AnimationPlayerComponent>(entity) {
                println!(
                    "{entity:?} {:?} t={:.2} speed={} playing={}",
                    p.source(),
                    p.time(),
                    p.speed(),
                    p.is_playing()
                );
            }
        }
        Ok(())
    }

    fn on_exit(&mut self, context: &mut SceneContext<'_>) -> Result<()> {
        if let Some(entity) = self.second.take() {
            context.despawn(entity);
        }
        self.loading = false;
        if let Some(demo) = self.demo.take() {
            context.unload_animation(demo.kick)?;
            context.unload_animation(demo.impact)?;
            println!("Both clips unloaded after despawn");
        }
        Ok(())
    }
}

// Both clips hold the contact pose briefly before the sphere flies away.
const HIT: f32 = 0.62;
const RELEASE: f32 = 0.72;
const END: f32 = 2.4;

fn create_kick(context: &SceneContext<'_>) -> Result<ModelAnimation> {
    let model = context.gltf_model_asset_id("skeletal_model")?;
    let hips = context.model_node_index(model, "Skeleton_torso_joint_1")?;
    let rest = context.model_node_transform(model, hips)?.translation;
    // Wind up, jump, extend, hold, retract, land, recover.
    let time = vec![0.0, 0.28, 0.49, HIT, RELEASE, 0.9, 1.12, 1.48, END];
    let movement = [
        (0.0, 0.0),
        (-0.09, -0.12),
        (0.17, 0.24),
        (0.36, 0.39),
        (0.36, 0.39),
        (0.24, 0.25),
        (0.12, -0.1),
        (0.0, 0.0),
        (0.0, 0.0),
    ];
    let positions = movement
        .into_iter()
        .map(|(forward, up)| [rest.x + forward, rest.y, rest.z + up])
        .collect();
    let bend = |name: &str, angles: [f32; 9]| -> Result<AnimationTrack> {
        let node = context.model_node_index(model, name)?;
        let rest = context.model_node_transform(model, node)?.rotation;
        let rotations = angles
            .into_iter()
            .map(|angle| {
                let q = Quaternion::from_angle_y(Deg(angle)) * rest;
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

    Ok(ModelAnimation {
        tracks: vec![
            bend(
                "leg_joint_R_1",
                [0., -32., -118., -90., -90., -105., -32., 0., 0.],
            )?,
            bend(
                "leg_joint_R_2",
                [0., 48., 104., -10., -10., 90., 48., 0., 0.],
            )?,
            bend("leg_joint_L_1", [0., 12., 18., 32., 32., 18., 15., 0., 0.])?,
            bend("leg_joint_L_2", [0., 20., 45., 48., 48., 35., 15., 0., 0.])?,
            bend(
                "Skeleton_torso_joint_2",
                [0., 24., 5., -26., -26., -8., 20., 0., 0.],
            )?,
            bend(
                "Skeleton_arm_joint_R",
                [0., 65., -35., -90., -90., -45., 40., 0., 0.],
            )?,
            bend(
                "Skeleton_arm_joint_L__4_",
                [0., -45., 50., 85., 85., 30., -35., 0., 0.],
            )?,
            AnimationTrack {
                node: hips,
                time,
                values: AnimationValues::Translation(positions),
                ..Default::default()
            },
        ],
        ..Default::default()
    })
}

const RADIUS: f32 = 0.26;

fn create_impact(context: &SceneContext<'_>) -> Result<ModelAnimation> {
    let model = context.gltf_model_asset_id("kick_sphere")?;
    let node = context.model_node_index(model, "AnimatedMorphSphere")?;
    let target_count = context.model_node_morph_target_count(model, node)?;
    anyhow::ensure!(target_count == 2, "Expected Ship and Blob morph targets");

    // Seconds, horizontal and vertical displacement, spin in degrees, Ship and Blob weights.
    let keys = [
        (0.0, 0.0, 0.0, -12.0, [0.0, 0.0]),
        (0.32, 0.0, 0.07, 8.0, [0.0, 0.0]),
        (HIT, 0.0, 0.0, 0.0, [0.0, 0.0]),
        (0.66, 0.0, 0.0, 0.0, [0.0, 0.65]),
        (RELEASE, 0.0, 0.0, 0.0, [0.0, 0.65]),
        (0.84, 0.48, 0.34, -65.0, [0.38, 0.0]),
        (1.02, 0.82, 0.48, -180.0, [0.0, 0.0]),
        (1.22, 0.93, 0.19, -295.0, [0.0, 0.7]),
        (1.46, 0.88, -0.71, -450.0, [0.0, 0.0]),
        (1.52, 0.88, -0.82, -450.0, [0.0, 0.6]),
        (1.72, 0.58, -0.08, -555.0, [0.28, 0.0]),
        (1.98, 0.22, 0.15, -680.0, [0.0, 0.0]),
        (2.16, 0.0, -0.04, -738.0, [0.0, 0.35]),
        (END, 0.0, 0.0, -732.0, [0.0, 0.0]),
    ];
    let mut time = Vec::with_capacity(keys.len());
    let mut positions = Vec::with_capacity(keys.len());
    let mut rotations = Vec::with_capacity(keys.len());
    let mut weights = Vec::with_capacity(keys.len() * target_count);
    for (seconds, y, z, angle, shape) in keys {
        time.push(seconds);
        positions.push([0.0, y / RADIUS, z / RADIUS]);
        let q = Quaternion::from_angle_x(Deg(angle)) * Quaternion::from_angle_z(Deg(20.0));
        rotations.push([q.v.x, q.v.y, q.v.z, q.s]);
        weights.extend(shape);
    }
    let rest = context.model_node_transform(model, node)?.scale;
    let scale = |width, height| [rest.x, rest.y * width, rest.z * height];
    let round = scale(1.0, 1.0);
    let squash = scale(0.48, 1.25);
    Ok(ModelAnimation {
        tracks: vec![
            AnimationTrack {
                node,
                time: vec![HIT, 0.66, RELEASE, 0.84, 1.46, 1.52, 1.72],
                values: AnimationValues::Scale(vec![
                    round, squash, squash, round, round, squash, round,
                ]),
                ..Default::default()
            },
            AnimationTrack {
                node,
                time: time.clone(),
                values: AnimationValues::Translation(positions),
                ..Default::default()
            },
            AnimationTrack {
                node,
                time: time.clone(),
                values: AnimationValues::Rotation(rotations),
                ..Default::default()
            },
            AnimationTrack {
                node,
                time,
                values: AnimationValues::Weights {
                    target_count,
                    values: weights,
                },
                ..Default::default()
            },
        ],
        ..Default::default()
    })
}

const TEST_MODEL: &str = "kick_reload_test";

struct Demo {
    fighter: EntityId,
    sphere: EntityId,
    kick: AnimationAssetId,
    impact: AnimationAssetId,
}

impl Demo {
    fn play(&self, ctx: &mut impl AnimationApi, speed: f32, time: f32) -> Result<()> {
        for (entity, clip) in [(self.fighter, self.kick), (self.sphere, self.impact)] {
            ctx.play_registered_animation(entity, clip)?;
            ctx.set_animation_looping(entity, false)?;
            ctx.set_animation_speed(entity, speed)?;
            ctx.set_animation_time(entity, time)?;
        }
        Ok(())
    }

    fn spawn_second(&self, ctx: &mut UpdateContext<'_>, model: &str) -> Result<EntityId> {
        let entity = ctx.spawn_gltf_model(
            model,
            Transform {
                position: vec3(0.0, -1.48, 0.0),
                rotation: vec3(90.0, 165.0, 0.0),
                scale: vec3(0.62, 0.62, 0.62),
            },
            None,
        )?;
        ctx.play_registered_animation(entity, self.kick)?;
        ctx.set_animation_time(entity, HIT)?;
        ctx.set_animation_speed(entity, 0.5)?;
        Ok(entity)
    }
}
