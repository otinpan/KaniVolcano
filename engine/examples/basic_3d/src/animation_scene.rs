use kani_volcano_engine::prelude::*;
use anyhow::Result;
use cgmath::vec3;
use winit::keyboard::KeyCode;
use crate::{ChangeSceneCommand};
use std::{cell::Cell, rc::Rc};

// Key::Delete -> despawn model -> release model
// Key::Space -> request_load_model -> load model
// Key::Enter -> spawn_gltf_model -> spawn model
// Key::Digit5 -> play_animation 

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
        crate::lighting::fixed_lights(context)?;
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
        let node_model=context.spawn_gltf_model(
            "animation_model",
            Transform{
                position: vec3(0.0,-2.0,0.0),
                ..Default::default()
            },
            None,
        )?;

        let count=context.animation_count(node_model)?;

        for index in 0..count{
            let name=context.animation_name(node_model, index)?;
            println!("aniation {index}: {}", name.unwrap_or("(unnamed)"));
        }

        let skeletal_model0=context.spawn_gltf_model(
            "skeletal_model",
            Transform{
                position: vec3(0.0,1.0,0.0),
                rotation: vec3(90.0,90.0,0.0),
                ..Default::default()
            },
            None
        )?;
        let skeletal_model1=context.spawn_gltf_model(
            "fox",
            Transform{
                position: vec3(0.0,3.0,0.0),
                rotation: vec3(90.0,90.0,0.0),
                scale: vec3(0.2,0.2,0.2),
            },
            None
        )?;

        let skeletal_model2=context.spawn_gltf_model(
            "robot",
            Transform { 
                position: vec3(0.0, 5.0,0.0), 
                rotation: vec3(90.0,90.0,0.0),
                scale: vec3(1.0, 1.0,1.0)
            },
            None
        )?;

        let morph_model0=context.spawn_gltf_model(
            "morph_cube",
            Transform{
                position: vec3(0.0, -5.0,0.0),
                rotation: vec3(90.0,90.0,0.0),
                ..Default::default()
            },
            None
        )?;
        let morph_model1=context.spawn_gltf_model(
            "morph_sphere",
            Transform{
                position: vec3(0.0, -7.0,0.0),
                rotation: vec3(90.0,90.0,0.0),
                ..Default::default()
            },
            None
        )?;


        anyhow::ensure!(count > 0, "Model 'fox' has no animations");
        self.bind_commands(
            context,
            node_model,
            skeletal_model0, 
            skeletal_model1, 
            skeletal_model2,
            morph_model0,
            morph_model1,
        );
        println!("N: node animation; 1-3: skeletal; 4-5: morph; Delete: despawn sphere; Space: load sphere; Enter: spawn sphere");

        Ok(())
    }

    fn add_update_systems(&mut self, context: &mut SceneContext<'_>){
        context.add_update_system("camera", CameraSystem);
        context.add_fixed_update_system("animation", AnimationSystem::default());
    }

    fn bind_commands(
        &mut self,
        context: &mut SceneContext<'_>, 
        node_anim: EntityId,
        skeletal0: EntityId,
        skeletal1: EntityId,
        skeletal2: EntityId,
        morph0: EntityId,
        morph1: EntityId,
    ){
        let morph1 = Rc::new(Cell::new(Some(morph1)));
        context.bind_input_command(
            KeyCode::Digit0,
            InputTrigger::Pressed,
            ChangeSceneCommand{
                next_scene: "EditAnimationScene".to_string(),
            },
        );

        context.bind_input_command(
            KeyCode::KeyN,
            InputTrigger::Pressed,
            StartAnimation { entity: node_anim },
        );

        context.bind_input_command(
            KeyCode::Digit1,
            InputTrigger::Pressed,
            StartSkeletalAnimation{ entity: skeletal0}
        );
        context.bind_input_command(
            KeyCode::Digit2,
            InputTrigger::Pressed,
            StartSkeletalAnimation{ entity: skeletal1}
        );
        context.bind_input_command(
            KeyCode::Digit3,
            InputTrigger::Pressed,
            StartSkeletalAnimation{ entity: skeletal2}
        );

        context.bind_input_command(
            KeyCode::Digit4,
            InputTrigger::Pressed,
            StartMorphAnimation{entity: Rc::new(Cell::new(Some(morph0)))}
        );

        context.bind_input_command(
            KeyCode::Space,
            InputTrigger::Pressed,
            LoadAssetsCommand
        );

        context.bind_input_command(
            KeyCode::Enter,
            InputTrigger::Pressed,
            SpawnGltfModel{
                entity: Rc::clone(&morph1),
                name: "morph_sphere".to_string(),
                transform: Transform{
                    position: vec3(0.0,-7.0,0.0),
                    rotation: vec3(90.0,90.0,0.0),
                    ..Default::default()
                }
            }
        );

        context.bind_input_command(
            KeyCode::Digit5,
            InputTrigger::Pressed,
            StartMorphAnimation{entity: Rc::clone(&morph1)}
        );

        context.bind_input_command(
            KeyCode::Delete,
            InputTrigger::Pressed,
            DespawnEntity{entity: morph1}
        )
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


struct LoadAssetsCommand;

impl Command for LoadAssetsCommand{
    fn id(&self) -> String{
        format!("load_assets")
    }

    fn execute(&self, context: &mut CommandContext<'_>) -> Result<()>{
        context.request_load_gltf_model(
            "morph_sphere",
            "assets/models/morph_sphere.glb",
            true,
        );

        Ok(())
    }
}

struct SpawnGltfModel{
    entity: Rc<Cell<Option<EntityId>>>,
    name: String,
    transform: Transform,
}

impl Command for SpawnGltfModel{
    fn id(&self) -> String{
        format!("spawn {}", self.name)
    }

    fn execute(&self, context: &mut CommandContext<'_>) -> Result<()>{
        if self.entity.get().is_some() {
            return Ok(());
        }
        if context.gltf_model_asset_id(&self.name).is_err() {
            println!("Model '{}' is not loaded yet", self.name);
            return Ok(());
        }
        let entity = context.spawn_gltf_model(self.name.as_str(),self.transform.clone(), None)?;
        self.entity.set(Some(entity));
        Ok(())
    }
}

struct DespawnEntity{
    entity: Rc<Cell<Option<EntityId>>>,
}

impl Command for DespawnEntity{
    fn id(&self) -> String{
        format!("despawn assets")
    }

    fn execute(&self, context: &mut CommandContext<'_>) -> Result<()>{
        if let Some(entity) = self.entity.take() {
            context.despawn(entity);
        }
        Ok(())
    }
}

struct StartSkeletalAnimation{
    entity: EntityId
}

impl Command for StartSkeletalAnimation{
    fn id(&self) -> String{
        format!("start skeletal animation {:?}", self.entity)
    }

    fn execute(&self, context: &mut CommandContext<'_>) -> Result<()>{
        context.play_animation(self.entity, 0)
    }
}

struct StartMorphAnimation{
    entity: Rc<Cell<Option<EntityId>>>,
}

impl Command for StartMorphAnimation{
    fn id(&self) -> String{
        format!("start morph animation {:?}", self.entity.get())
    }

    fn execute(&self, context: &mut CommandContext<'_>) -> Result<()>{
        if let Some(entity) = self.entity.get() {
            context.play_animation(entity, 0)?;
        }
        Ok(())
    }
}
