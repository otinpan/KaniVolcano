//! Run from engine/ with cargo run --release -p kani-volcano-engine --example first_scene
use anyhow::Result;
use cgmath::vec3;
use kani_volcano_engine::prelude::*;

fn main() -> Result<()> {
    let config = EngineConfig {
        title: "KaniVolcano | First scene".into(),
        ..Default::default()
    };
    run(config, |app| {
        app.add_scene(Tower)?;
        app.set_current_scene("Tower")?;
        Ok(())
    })
}

struct Tower;

impl Scene for Tower {
    fn name(&self) -> String {
        "Tower".into()
    }

    fn on_enter(&mut self, ctx: &mut SceneContext<'_>) -> Result<()> {
        let camera = ctx.spawn();
        ctx.add_component(
            camera,
            TransformComponent {
                transform: Transform {
                    position: vec3(6.0, 0.0, 2.0),
                    ..Default::default()
                },
            },
        )?;
        ctx.add_component(
            camera,
            CameraComponent {
                target: vec3(0.0, 0.0, 0.0),
                up: vec3(0.0, 0.0, 1.0),
                fov_y: 42.0,
                near: 0.1,
                far: 50.0,
                yaw: std::f32::consts::PI,
                pitch: -0.32,
            },
        )?;
        ctx.add_update_system("camera", CameraSystem);
        ctx.add_update_system("spin", RotatorSystem::default());

        for (y, color) in [(-2.5, vec3(1.0, 0.25, 0.04)), (2.5, vec3(0.03, 0.6, 1.0))] {
            ctx.spawn_point_light(
                vec3(2.0, y, 2.5),
                PointLightComponent {
                    color,
                    intensity: 3.0,
                    range: 9.0,
                },
            )?;
        }

        for i in -5..=5 {
            let layer = i as f32;
            let tile = ctx.spawn_cuboid_3d(
                vec3(0.0, 0.0, layer * 0.26),
                2.0,
                0.16,
                2.0,
                vec3(0.0, 0.0, layer * 10.0),
                vec3(0.85, 0.85, 0.9),
                1.0,
                None,
                PipelineKey::Lit3D,
            )?;
            ctx.add_component(
                tile,
                RotatorComponent {
                    speed: vec3(0.0, 0.0, 25.0 + layer * 3.0),
                },
            )?;
        }
        Ok(())
    }

    fn update(&mut self, _ctx: &mut UpdateContext<'_>) -> Result<()> {
        Ok(())
    }

    fn on_exit(&mut self, _ctx: &mut SceneContext<'_>) -> Result<()> {
        Ok(())
    }
}
