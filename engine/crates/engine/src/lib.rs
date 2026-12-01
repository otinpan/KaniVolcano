#![allow(
    dead_code,
    unsafe_op_in_unsafe_fn,
    unused_variables,
    clippy::too_many_arguments,
    clippy::unnecessary_wraps
)]

mod app;
mod component;
mod ecs;
mod gltf;
mod input;
mod primitive;
mod resources;
mod runner;
mod scene;
mod scene_manager;
mod system;
mod time;
mod world;

pub use app::App;
pub use component::GlobalTransform;
pub use system::TransformSystem;
pub use component::{
    Camera, CameraComponent, Component, Material, MeshRenderer, Name, PendingPrimitiveMesh,
    Rotator, SceneId, SceneOwned, Tags, Visibility, Text, TextPipeline, AudioSource,
    DrawOrder, AlphaMode, ParentComponent, GltfModelRoot, NodeTransform,
};
pub use ecs::{ComponentPool, EntityId, Registry};
pub use input::Input;
pub use primitive::{PrimitiveMesh, PrimitiveShape, PrimitiveType};
pub use renderer_vulkan::{Msaa, PipelineKey, TextureColorSpace, VertexLayout};
pub use resources::{
    MeshAsset, MeshAssetId, TextureAsset, TextureAssetId, Resources, FontAssetId, FontAsset, AudioAsset, AudioAssetId,
    AudioEmitterId, AudioEmitterResource, AudioBusId, AudioBusResource,
    AudioPlaybackId, AudioPlaybackResource, GltfModelAsset, GltfModelAssetId, GltfTextureHandle,
};
pub use runner::{EngineConfig, run};
pub use scene::{Scene, SceneContext};
pub use scene_manager::SceneManager;
pub use system::{
    AssetApi, AssetLoadApi, CameraSystem, Command, CommandContext, CommandQueue, CommandRef, CommandSystem,
    CreatePrimitiveCommand, DebugMonitor, DespawnLastCommand, EntityApi, InputApi, InputSystem,
    InputTrigger, KeyBinding, ObjectApi, RenderCommand, RenderCommandApi, RenderCommandQueue,
    RenderSystem, RotatorSystem, SceneCommand, SceneCommandApi, SceneCommandQueue, Scheduler,
    SpawnPrimitiveCommand, SpawnVikingRoomCommand, TimeApi, UpdateContext,
    UpdatePrimitiveMeshesCommand, UpdateSystem, TextRenderSystem, TextLayout, ThreadProfilerSystem,
    AssetLoadCommand, AssetLoadCommandQueue, AssetLoadSystem, AssetLoadOutcome, AssetKind,
    AudioCommand, AudioCommandQueue, AudioApi, AudioBusSettings, AudioBusType, AudioEmitterSettings, AudioSend,
    AudioCommandSystem, JobSystem, JobSystemHandle, JobApi,
    JobId, JobInfo, JobProfiler, JobRunSegment, WorkerHistory, WorkerId, FiberId,
    TimeManager, TimeManagementCommand, TimeManagementCommandQueue, TimeManagementApi, DebugPauseCommand,
};
pub use time::Time;
pub use kani_volcano_audio::PlaybackSettings;
pub use world::World;

pub mod prelude {
    pub use crate::{GlobalTransform, TransformSystem, NodeTransform};
    pub use crate::{
        App, AssetApi, AssetLoadApi, AudioApi, JobApi, Camera, CameraSystem, Command, CommandContext, Component, EngineConfig,
        EntityApi, EntityId, InputApi, InputTrigger, Material, MeshAssetId, MeshRenderer, Name,
        Msaa, ObjectApi, PipelineKey, TextureColorSpace, PrimitiveShape, PrimitiveType, RenderCommandApi, Rotator,
        RotatorSystem, ThreadProfilerSystem, Scene, SceneCommandApi, SceneContext, SceneId, SceneOwned, Tags, TimeApi,
        UpdateContext, UpdateSystem, Visibility, run, Text, TextPipeline, TimeManagementApi,
        AudioEmitterSettings, AudioAssetId, AudioBusId, AudioEmitterId, AudioPlaybackId, AudioSend,
        AudioBusSettings, AudioBusType, AudioSource, PlaybackSettings, JobSystemHandle, DebugPauseCommand,
        DrawOrder, AlphaMode, GltfModelAssetId, GltfModelRoot, ParentComponent, TextureAssetId,
    };

    pub use kani_volcano_math::Transform;
}
