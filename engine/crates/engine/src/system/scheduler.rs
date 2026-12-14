use anyhow::Result;
use super::api::register_job_system;
use kani_volcano_audio::{
    AudioSystem,
};
use super::{
    Command, CommandContext, CommandQueue, CommandSystem, InputSystem, InputTrigger,
    RenderCommandQueue, RenderContext, RenderSystem, ScheduledUpdateSystem, UpdateContext,
    UpdateSystem, TextRenderSystem, AssetLoadSystem, AssetLoadCommandQueue, AssetLoadOutcome,
    AudioCommandQueue, AudioCommandSystem, JobSystem, TimeManagementCommandQueue,
    SkinningSystem,
};

use crate::{Input, Resources, SceneCommandQueue, Time, World};
use cgmath::Vector3;
use renderer_vulkan::VulkanRenderer;

pub type Vec3 = Vector3<f32>;

pub struct Scheduler {
    pub command_system: CommandSystem,
    pub input_system: InputSystem,
    debug_input_system: InputSystem,
    pub render_system: RenderSystem,
    pub text_render_system: TextRenderSystem,
    pub asset_load_system: Option<AssetLoadSystem>,
    pub audio_command_system: AudioCommandSystem,
    pub job_system: JobSystem,
    pub render_commands: RenderCommandQueue,
    pub asset_load_commands: AssetLoadCommandQueue,
    pub audio_commands: AudioCommandQueue,
    pub time_management_commands: TimeManagementCommandQueue,
    update_systems: Vec<ScheduledUpdateSystem>,
    fixed_update_systems: Vec<ScheduledUpdateSystem>,
}

impl Scheduler {
    pub fn with_input_system(input_system: InputSystem) -> Self {
        Self {
            input_system,
            ..Default::default()
        }
    }

    pub fn new(
        command_system: CommandSystem,
        input_system: InputSystem,
        render_system: RenderSystem,
        text_render_system: TextRenderSystem,
        asset_load_system: Option<AssetLoadSystem>,
        audio_command_system: AudioCommandSystem,
        job_system: JobSystem,
        render_commands: RenderCommandQueue,
        asset_load_commands: AssetLoadCommandQueue,
        audio_commands: AudioCommandQueue,
        time_management_commands: TimeManagementCommandQueue,
        update_systems: Vec<ScheduledUpdateSystem>,
        fixed_update_systems: Vec<ScheduledUpdateSystem>,
    ) -> Self {
        Self {
            command_system,
            input_system,
            debug_input_system: InputSystem::new(),
            render_system,
            text_render_system,
            asset_load_system,
            job_system,
            audio_commands,
            render_commands,
            asset_load_commands,
            time_management_commands,
            audio_command_system,
            update_systems,
            fixed_update_systems,
        }
    }

    pub fn add_update_system<S>(&mut self, name: &str, system: S)
    where
        S: UpdateSystem + 'static,
    {
        if self.update_systems.iter().any(|s| s.name == name) {
            return;
        }

        self.update_systems.push(ScheduledUpdateSystem {
            name: name.to_string(),
            system: Box::new(system),
            enabled: true,
        });
    }

    pub fn add_fixed_update_system<S>(&mut self, name: &str, system: S)
    where 
        S: UpdateSystem + 'static,
    {
        if self.fixed_update_systems.iter().any(|s| s.name==name){
            return;
        }

        self.fixed_update_systems.push(ScheduledUpdateSystem{
            name: name.to_string(),
            system: Box::new(system),
            enabled: true,
        })
    }

    pub fn remove_update_system(&mut self, name: &str) -> bool {
        let before_len = self.update_systems.len();
        self.update_systems
            .retain(|scheduled_system| scheduled_system.name != name);

        self.update_systems.len() != before_len
    }

    pub fn reset_scene_runtime(&mut self) {
        self.render_system.clear_deformations();
        self.input_system.reset();
        self.debug_input_system.reset();
        self.update_systems.clear();
        self.fixed_update_systems.clear();
    }

    pub fn bind_key<C>(&mut self, key: winit::keyboard::KeyCode, trigger: InputTrigger, command: C)
    where
        C: Command + 'static,
    {
        self.input_system.bind_in_place(key, trigger, command);
    }

    pub fn run_input_stage(&self, input: &Input) -> CommandQueue {
        self.input_system.update(input)
    }

    /// Registers a command that runs even while the simulation is paused.
    pub fn bind_debug_key<C>(&mut self, key: winit::keyboard::KeyCode, trigger: InputTrigger, command: C)
    where
        C: Command + 'static,
    {
        self.debug_input_system.bind_in_place(key, trigger, command);
    }

    pub fn run_debug_input_stage(&self, input: &Input) -> CommandQueue {
        self.debug_input_system.update(input)
    }

    pub fn run_command_stage(
        &mut self,
        commands: &mut CommandQueue,
        world: &mut World,
        input: &Input,
        resources: &mut Resources,
        scene_commands: &mut SceneCommandQueue,
    ) -> Result<()> {
        let mut context = CommandContext::new(
            commands,
            world,
            input,
            resources,
            &mut self.render_commands,
            &mut self.asset_load_commands,
            &mut self.audio_commands,
            scene_commands,
            &mut self.time_management_commands,
        );

        self.command_system.update(&mut context)
    }

    pub fn run_update_stage(
        &mut self,
        world: &mut World,
        input: &Input,
        time: &Time,
        resources: &mut Resources,
        scene_commands: &mut SceneCommandQueue,
    ) -> Result<()> {
        let _jobs_guard = register_job_system(self.job_system.handle());
        let mut context = UpdateContext::new(
            world,
            input,
            time,
            resources,
            &mut self.render_commands,
            &mut self.asset_load_commands,
            &mut self.audio_commands,
            scene_commands,
            &mut self.time_management_commands,
        );

        for scheduled_system in &mut self.update_systems {
            if scheduled_system.enabled {
                scheduled_system.system.update(&mut context)?
            }
        }
        Ok(())
    }

    pub fn run_fixed_update_stage(
        &mut self,
        world: &mut World,
        input: &Input,
        time: &Time,
        resources: &mut Resources,
        scene_commands: &mut SceneCommandQueue,
    ) -> Result<()>{
        let _jobs_guard = register_job_system(self.job_system.handle());
        let mut context = UpdateContext::new(
            world,
            input,
            time,
            resources,
            &mut self.render_commands,
            &mut self.asset_load_commands,
            &mut self.audio_commands,
            scene_commands,
            &mut self.time_management_commands,
        );

        for scheduled_system in &mut self.fixed_update_systems {
            if scheduled_system.enabled {
                scheduled_system.system.update(&mut context)?
            }
        }
        Ok(())
    }

    pub fn load_asset_stage(
        &mut self,
    ) -> Result<()>{
        if self.asset_load_commands.is_empty(){
            return Ok(())
        }

        if self.asset_load_system.is_none(){
            self.asset_load_system=Some(AssetLoadSystem::new()?);
        }

        if let Some(system) = &mut self.asset_load_system{
            system.load_asset_stage(&mut self.asset_load_commands)?;
        }

        Ok(())
    }

    pub unsafe fn register_asset_stage(
        &mut self,
        renderer: &mut VulkanRenderer,
        audio_system: &mut AudioSystem,
        resources: &mut Resources,
    ) -> Result<Vec<AssetLoadOutcome>>{
        match &mut self.asset_load_system{
            Some(system) => unsafe{
                system.register_asset_stage(
                    renderer,
                    audio_system,
                    resources,
                )
            },
            None => Ok(Vec::new()),
        }
    }

    pub fn run_render_stage(
        &mut self,
        world: &mut World,
        renderer: &mut VulkanRenderer,
        resources: &mut Resources,
    ) -> Result<()> {
        // Run after gameplay updates, including frames where simulation is paused.
        super::TransformSystem::default().update_world(world)?;
        super::SkinningSystem::default().update_world(world,resources)?;
        let mut context = RenderContext::new(world, resources, renderer, &mut self.render_commands);

        self.render_system.update(&mut context)?;
        self.text_render_system.update(&mut context)?;

        Ok(())
    }

    pub fn run_audio_stage(
        &mut self,
        audio_system: &mut AudioSystem,
        resources: &mut Resources,
    ) -> Result<()>{
        self.audio_command_system.run(
            &mut self.audio_commands,
            resources,
            audio_system
        )
    }


}

impl Default for Scheduler {
    fn default() -> Self {
        let parallelism = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(1);

        let worker_count = parallelism.saturating_sub(1).max(1);
        let fiber_count = worker_count * 4;
        let stack_size = 0;

        let job_system = JobSystem::new(
            worker_count,
            fiber_count,
            stack_size,
        ).expect("failed to create job system");

        Self {
            command_system: CommandSystem,
            input_system: InputSystem::new(),
            debug_input_system: InputSystem::new(),
            render_system: RenderSystem::default(),
            text_render_system: TextRenderSystem::default(),
            asset_load_system: None,
            job_system,
            audio_command_system: AudioCommandSystem::default(),
            render_commands: RenderCommandQueue::default(),
            asset_load_commands: AssetLoadCommandQueue::default(),
            audio_commands: AudioCommandQueue::default(),
            time_management_commands: TimeManagementCommandQueue::default(),
            update_systems: Vec::new(),
            fixed_update_systems: Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct ResumeCommand;

    impl Command for ResumeCommand {
        fn id(&self) -> String {
            "resume".to_string()
        }

        fn execute(&self, context: &mut CommandContext<'_>) -> Result<()> {
            use crate::TimeManagementApi;
            context.resume();
            Ok(())
        }
    }

    #[test]
    fn debug_input_can_resume_without_running_game_commands() {
        use crate::{TimeManager, TimeManagementCommand};
        use winit::keyboard::KeyCode;

        let mut scheduler = Scheduler::default();
        scheduler.bind_key(KeyCode::Space, InputTrigger::Pressed, ResumeCommand);
        scheduler.bind_debug_key(KeyCode::KeyR, InputTrigger::Pressed, ResumeCommand);
        let mut manager = TimeManager::default();
        scheduler.time_management_commands.push(TimeManagementCommand::Pause);
        manager.apply(&mut scheduler.time_management_commands);
        let mut input = Input::default();
        input.press_key(KeyCode::Space);
        assert!(scheduler.run_debug_input_stage(&input).is_empty());
        input.press_key(KeyCode::KeyR);
        let mut commands = scheduler.run_debug_input_stage(&input);
        assert_eq!(commands.len(), 1);
        scheduler.run_command_stage(
            &mut commands,
            &mut World::default(),
            &input,
            &mut Resources::default(),
            &mut SceneCommandQueue::default(),
        ).unwrap();
        manager.apply(&mut scheduler.time_management_commands);
        assert!(!manager.is_paused());
        assert!(scheduler.time_management_commands.is_empty());
    }

    struct TestUpdateSystem;

    impl UpdateSystem for TestUpdateSystem {
        fn update(&mut self, _context: &mut UpdateContext<'_>) -> Result<()> {
            Ok(())
        }
    }

    #[test]
    fn remove_update_system_removes_system_by_name() {
        let mut scheduler = Scheduler::default();
        scheduler.add_update_system("first", TestUpdateSystem);
        scheduler.add_update_system("second", TestUpdateSystem);

        assert_eq!(scheduler.update_systems.len(), 2);
        assert!(scheduler.remove_update_system("first"));
        assert_eq!(scheduler.update_systems.len(), 1);
        assert_eq!(scheduler.update_systems[0].name, "second");
    }

    #[test]
    fn remove_update_system_returns_false_when_missing() {
        let mut scheduler = Scheduler::default();
        scheduler.add_update_system("first", TestUpdateSystem);

        assert!(!scheduler.remove_update_system("missing"));
        assert_eq!(scheduler.update_systems.len(), 1);
        assert_eq!(scheduler.update_systems[0].name, "first");
    }
}
