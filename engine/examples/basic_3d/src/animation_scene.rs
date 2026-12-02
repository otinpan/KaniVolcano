use kani_volcano_engine::prelude::*;
use anyhow::Result;
use cgmath::vec3;
use winit::keyboard::KeyCode;
use crate::{ChangeSceneCommand};

pub struct AnimationScene{
    scene_id: SceneId,
}

impl Scene for AnimationScene{
    fn name(&self) -> String{
        "AnimationScene".to_string()
    }

    fn on_enter(&mut self, context: &mut SceneContext<'_>) -> Result<()>{
        self.scene_id=context.scene_id();
        self.create_camera(context)?;
        self.add_update_systems(context);
        self.create_models(context)?;
        Ok(())
    }

    fn update(&mut self, _context: &mut UpdateContext<'_>) -> Result<()>{
        Ok(())
    }

    fn on_exit(&mut self, _context: &mut SceneContext<'_>) -> Result<()>{
        Ok(())
    }
}

impl AnimationScene{
    fn create_camera(&mut self, context: &mut SceneContext<'_>) -> Result<()> {
        let camera = context.spawn();
        context.add_component(camera, TransformComponent { transform: Transform {
            position: vec3(3.0, 0.0, 1.0),
            ..Default::default()
        } })?;
        context.add_component(
            camera,
            CameraComponent {
                up: vec3(0.0, 0.0, 1.0),
                // A valid initial direction is needed before CameraSystem's first update.
                target: vec3(0.0, 0.0, 1.0),
                fov_y: 45.0,
                near: 0.1,
                far: 100.0,
                yaw: std::f32::consts::PI,
                pitch: 0.0,
            },
        )?;

        Ok(())
    }
    fn create_models(&mut self, context: &mut SceneContext<'_>) -> Result<()>{
        let model=context.spawn_gltf_model(
            "animation_model",
            Transform{
                position: vec3(0.0,0.0,0.0),
                ..Default::default()
            },
            None,
        )?;

        let count=context.animation_count(model)?;

        for index in 0..count{
            let name=context.animation_name(model, index)?;
            println!("animation {index}: {}", name.unwrap_or("(unnamed)"));
        }

        anyhow::ensure!(count > 0, "Model 'fox' has no animations");
        self.bind_commands(context, model);
        println!("Space: play/restart animation 0");

        Ok(())
    }

    fn add_update_systems(&mut self, context: &mut SceneContext<'_>){
        context.add_update_system("camera", CameraSystem);
        context.add_fixed_update_system("animation", AnimationSystem::default());
    }

    fn bind_commands(&mut self, context: &mut SceneContext<'_>, entity: EntityId){
        context.bind_input_command(
            KeyCode::Digit0,
            InputTrigger::Pressed,
            ChangeSceneCommand{
                next_scene: "Basic3dScene".to_string(),
            },
        );

        context.bind_input_command(
            KeyCode::Space,
            InputTrigger::Pressed,
            StartAnimation { entity },
        );

    }
}

impl Default for AnimationScene{
    fn default() -> Self{
        Self { scene_id: SceneId(0)}
    }
}
struct StartAnimation{
    entity: EntityId
}

impl Command for StartAnimation{
    fn id(&self) -> String{
        format!("start animation {:?}", self.entity)
    }

    fn execute(&self, context: &mut CommandContext<'_>) -> Result<()>{
        context.play_animation(self.entity, 0)
    }
}
