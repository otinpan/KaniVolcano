#![allow(
    dead_code,
    unsafe_op_in_unsafe_fn,
    unused_variables,
    clippy::too_many_arguments,
    clippy::unnecessary_wraps
)]

mod api;
mod command;
mod input_system;
mod render_command;
mod render_system;
mod scene_command;
mod scheduler;
mod update;
mod text_render_system;
mod asset_load_system;
mod asset_load_command;
mod audio_command_system;
mod audio_command;
mod job;
mod time_management;

pub use api::{
    AnimationApi, LightApi,
    AssetApi, EntityApi, InputApi, ObjectApi, RenderCommandApi, SceneCommandApi, TimeApi, AssetLoadApi, AudioApi, JobApi, 
    TimeManagementApi,
};
pub use command::{
    Command, CommandContext, CommandSystem, CreatePrimitiveCommand, DebugMonitor,
    DespawnLastCommand, SpawnPrimitiveCommand, SpawnVikingRoomCommand,
    UpdatePrimitiveMeshesCommand, DebugPauseCommand,
};
pub use input_system::{CommandQueue, CommandRef, InputSystem, InputTrigger, KeyBinding};
pub use render_command::{RenderCommand, RenderCommandQueue};
pub use render_system::{RenderContext, RenderSystem};
pub use scene_command::{SceneCommand, SceneCommandQueue};
pub use scheduler::Scheduler;
pub use update::{
    SkinningSystem,
    AnimationSystem, CameraSystem, RotatorSystem, ScheduledUpdateSystem, ThreadProfilerSystem, TransformSystem,
    UpdateContext, UpdateSystem};
pub use text_render_system::{TextRenderSystem, TextLayout};
pub use asset_load_system::{AssetLoadSystem, AssetLoadOutcome, AssetKind};
pub use asset_load_command::{AssetLoadCommand, AssetLoadCommandQueue};
pub use audio_command::{AudioCommand, AudioCommandQueue, AudioBusSettings, AudioBusType, AudioEmitterSettings, AudioSend};
pub use audio_command_system::{AudioCommandSystem};
pub use job::{JobSystem, JobSystemHandle, JobScope};
pub use job::{JobId, JobInfo, JobProfiler, JobRunSegment, WorkerHistory, WorkerId, FiberId};
pub use time_management::{TimeManagementCommand, TimeManagementCommandQueue, TimeManager};
