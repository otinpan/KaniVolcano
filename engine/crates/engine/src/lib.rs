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
pub use system::{AnimationApi, AnimationSystem, LightApi, TransformSystem, SkinningSystem};
pub use component::{
    CameraComponent, Component, Material, MeshRendererComponent, NameComponent, PendingPrimitiveMeshComponent,
    RotatorComponent, SceneId, SceneOwnedComponent, TagsComponent, VisibilityComponent, TextComponent, TextPipeline, AudioSourceComponent,
    DrawOrderComponent, AlphaMode, ParentComponent, GltfModelRootComponent, NodeTransformComponent,
    GlobalTransformComponent, TransformComponent, AnimationPlayerComponent, AnimationSource, SkinningComponent, MorphComponent,
    SpotLightComponent, PointLightComponent, DirectionalLightComponent, AmbientLightComponent,
};
pub use ecs::{ComponentPool, EntityId, Registry};
pub use input::Input;
pub use primitive::{PrimitiveMesh, PrimitiveShape, PrimitiveType};
pub use renderer_vulkan::{Msaa, PipelineKey, TextureColorSpace, VertexLayout};
pub use resources::{
    MeshAsset, MeshAssetId, TextureAsset, TextureAssetId, Resources, FontAssetId, FontAsset, AudioAsset, AudioAssetId,
    AudioEmitterId, AudioEmitterResource, AudioBusId, AudioBusResource,
    AudioPlaybackId, AudioPlaybackResource, GltfModelAsset, GltfModelAssetId, GltfTextureHandle,
    AnimationAsset, AnimationAssetId,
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
pub use kani_volcano_animation::{ModelAnimation, AnimationTrack, AnimationValues, Interpolation,};
pub use world::World;

pub mod prelude {
    pub use crate::{LightApi, AmbientLightComponent, DirectionalLightComponent, PointLightComponent, SpotLightComponent};
    pub use crate::SkinningSystem;
    pub use crate::{AnimationApi, AnimationSystem, AnimationPlayerComponent, AnimationSource, SkinningComponent, MorphComponent};
    pub use crate::{GlobalTransformComponent, TransformSystem, NodeTransformComponent, TransformComponent};
    pub use crate::{
        App, AssetApi, AssetLoadApi, AudioApi, JobApi, CameraComponent, CameraSystem, Command, CommandContext, Component, EngineConfig,
        EntityApi, EntityId, InputApi, InputTrigger, Material, MeshAssetId, MeshRendererComponent, NameComponent,
        Msaa, ObjectApi, PipelineKey, TextureColorSpace, VertexLayout, PrimitiveShape, PrimitiveType, RenderCommandApi, RotatorComponent,
        RotatorSystem, ThreadProfilerSystem, Scene, SceneCommandApi, SceneContext, SceneId, SceneOwnedComponent, TagsComponent, TimeApi,
        UpdateContext, UpdateSystem, VisibilityComponent, run, TextComponent, TextPipeline, TimeManagementApi,
        AudioEmitterSettings, AudioAssetId, AudioBusId, AudioEmitterId, AudioPlaybackId, AudioSend,
        AudioBusSettings, AudioBusType, AudioSourceComponent, PlaybackSettings, JobSystemHandle, DebugPauseCommand,
        DrawOrderComponent, AlphaMode, GltfModelAsset, GltfModelAssetId, GltfModelRootComponent, ParentComponent, TextureAssetId,
        AnimationAsset, AnimationAssetId, FontAssetId, AssetLoadOutcome, AssetKind,
    };

    pub use crate::{
        ModelAnimation, AnimationTrack, AnimationValues, Interpolation,
    };

    pub use kani_volcano_math::Transform;
}
