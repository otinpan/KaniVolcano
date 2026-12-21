use cgmath::{Matrix4, Vector3, vec3};
use vulkanalia::prelude::v1_0::*;
use std::collections::HashMap;

use super::model::MeshData;
use super::uniform::{MAX_POINT_LIGHTS, MAX_SPOT_LIGHTS};
use super::vertex::{DebugLineVertex, Mesh3DVertex, SourceVertex, VertexLayout};
use kani_volcano_math::Transform;

#[derive(Clone, Debug, Default)]
pub struct VulkanData {
    pub deferred_upload_cleanup: std::cell::RefCell<super::buffer::DeferredUploadCleanup>,
    // Debug
    pub messenger: vk::DebugUtilsMessengerEXT,
    // Surface
    pub surface: vk::SurfaceKHR,
    // Physical Device
    pub physical_device: vk::PhysicalDevice,
    pub msaa_samples: vk::SampleCountFlags,
    pub graphics_queue: vk::Queue,
    pub present_queue: vk::Queue,
    // Swapchain
    pub swapchain_format: vk::Format,
    pub swapchain_extent: vk::Extent2D,
    pub swapchain: vk::SwapchainKHR,
    pub swapchain_images: Vec<vk::Image>,
    // Image views
    pub swapchain_image_views: Vec<vk::ImageView>,
    // Pipeline
    pub render_pass: vk::RenderPass,
    pub pipelines: Vec<GraphicsPipeline>,
    // Descriptors
    pub global_descriptor_set_layout: vk::DescriptorSetLayout,
    pub pbr_global_descriptor_set_layout: vk::DescriptorSetLayout,
    pub material_descriptor_set_layout: vk::DescriptorSetLayout,
    pub pbr_material_descriptor_set_layout: vk::DescriptorSetLayout,
    pub light_descriptor_set_layout: vk::DescriptorSetLayout,
    pub skybox_descriptor_set_layout: vk::DescriptorSetLayout,
    pub skinning_descriptor_set_layout: vk::DescriptorSetLayout,
    pub morph_descriptor_set_layout: vk::DescriptorSetLayout,
    pub global_descriptor_sets: Vec<vk::DescriptorSet>,
    pub pbr_global_descriptor_sets: Vec<vk::DescriptorSet>,
    pub material_descriptor_sets: Vec<Option<MaterialDescriptor>>,
    pub material_descirptor_pools: Vec<MaterialDescriptorPool>,
    pub pbr_material_descriptor_sets: HashMap<[TextureHandle;5], PbrMaterialDescriptor>,
    pub pbr_material_descriptor_pools: Vec<vk::DescriptorPool>,
    pub light_descriptor_sets: Vec<vk::DescriptorSet>,
    pub skybox_descriptor_sets: Vec<vk::DescriptorSet>,
    pub skinning_descriptor_sets: Vec<vk::DescriptorSet>,
    pub skinning_descriptor_pool: vk::DescriptorPool,
    pub morph_descriptor_sets: Vec<Option<MorphDescriptor>>,
    pub morph_descriptor_pools: Vec<MorphDescriptorPool>,
    pub morph_dummy_descriptor: Option<MorphDescriptor>,
    pub morph_dummy_buffer: vk::Buffer,
    pub morph_dummy_memory: vk::DeviceMemory,
    pub descriptor_pool: vk::DescriptorPool,
    // Framebuffers
    pub framebuffers: Vec<vk::Framebuffer>,
    // Command Pool
    pub command_pool: vk::CommandPool,
    // Color
    pub color_image: vk::Image,
    pub color_image_memory: vk::DeviceMemory,
    pub color_image_view: vk::ImageView,
    // Mesh/Object data for the next renderer step.
    pub meshes: Vec<Option<Mesh>>,
    pub render_objects: Vec<RenderItem>,
    pub text_render_objects: Vec<TextRenderItem>,
    pub skybox: Option<RenderSkybox>,
    // Buffers
    pub uniform_buffers: Vec<vk::Buffer>,
    pub uniform_buffers_memory: Vec<vk::DeviceMemory>,
    // One 16-byte camera world-position UBO per swapchain image.
    pub pbr_camera_uniform_buffers: Vec<vk::Buffer>,
    pub pbr_camera_uniform_buffers_memory: Vec<vk::DeviceMemory>,
    pub light_uniform_buffers: Vec<vk::Buffer>,
    pub light_uniform_buffers_memory: Vec<vk::DeviceMemory>,
    // Command Buffers
    pub command_pools: Vec<vk::CommandPool>,
    pub command_buffers: Vec<vk::CommandBuffer>,
    pub secondary_command_buffers: Vec<Vec<vk::CommandBuffer>>,
    // Sync Objects
    pub image_available_semaphores: Vec<vk::Semaphore>,
    pub render_finished_semaphores: Vec<vk::Semaphore>,
    pub in_flight_fences: Vec<vk::Fence>,
    pub images_in_flight: Vec<vk::Fence>,
    // Texture Image
    pub textures: Vec<Option<Texture>>,
    pub skybox_textures: Vec<Texture>,
    pub texture_sampler: vk::Sampler,
    // Depth
    pub depth_image: vk::Image,
    pub depth_image_memory: vk::DeviceMemory,
    pub depth_image_view: vk::ImageView,
    // Camera
    pub camera: RenderCamera,
    // Light
    pub lights: RenderLights,
}

#[derive(Clone, Debug)]
pub struct MaterialDescriptor{
    pub set: vk::DescriptorSet, // set is reference of resources which is sent to shader
    pub pool_index: usize, // pool is region that allocate descriptor set
}

#[derive(Clone, Debug)]
pub struct PbrMaterialDescriptor{
    pub set: vk::DescriptorSet,
    pub pool_index: usize,
}

#[derive(Clone, Debug)]
pub struct MorphDescriptor {
    pub set: vk::DescriptorSet,
    /// Pool to return this set to when its mesh is released.
    pub pool_index: usize,
    /// Generation of the weight buffer currently referenced by this set.
    pub weight_buffer_generation: u64,
}

#[derive(Clone, Debug)]
pub struct MorphDescriptorPool {
    pub handle: vk::DescriptorPool,
    pub capacity: u32,
    pub live_sets: u32,
}



#[derive(Clone, Debug)]
pub struct MaterialDescriptorPool{
    pub handle: vk::DescriptorPool,
    pub capacity: u32,
    pub live_sets: u32,
}

#[derive(Clone, Debug)]
pub struct Mesh {
    pub vertex_buffer: vk::Buffer,
    pub vertex_buffer_memory: vk::DeviceMemory,
    pub vertex_buffer_size: vk::DeviceSize,

    pub index_buffer: vk::Buffer,
    pub index_buffer_memory: vk::DeviceMemory,
    pub index_buffer_size: vk::DeviceSize,

    pub index_count: u32,
    pub vertex_layout: VertexLayout,

    // morph animation
    pub morph: Option<MorphTargetBuffer>,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub struct MeshHandle {
    pub index: usize,
    pub vertex_layout: VertexLayout,
}

impl MeshHandle {
    pub const fn new(index: usize, vertex_layout: VertexLayout) -> Self {
        Self {
            index,
            vertex_layout,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Texture {
    pub image: vk::Image,
    pub image_memory: vk::DeviceMemory,
    pub image_view: vk::ImageView,
    pub mip_levels: u32,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub struct TextureHandle(pub usize);

/// GPU variants of one glTF texture. Unused color spaces remain None.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GltfTextureHandle {
    pub srgb: Option<TextureHandle>,
    pub linear: Option<TextureHandle>,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub struct SkyboxTextureHandle(pub usize);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PipelineKey {
    Mesh3D,
    DebugLine3D,
    Transparent3D,
    Lit3D,
    Pbr3D,
    SkinnedPbr3D,
    Ui2D,
    Skybox,
    TextUi2D,
    Text3D,
}

impl PipelineKey {
    pub const fn required_vertex_layout(self) -> VertexLayout {
        match self {
            PipelineKey::Mesh3D => VertexLayout::Mesh3D,
            PipelineKey::Transparent3D => VertexLayout::Mesh3D,
            PipelineKey::DebugLine3D => VertexLayout::DebugLine3D,
            PipelineKey::Lit3D => VertexLayout::Lit3D,
            PipelineKey::Pbr3D => VertexLayout::Lit3D,
            PipelineKey::SkinnedPbr3D => VertexLayout::SkinnedVertex,
            PipelineKey::Ui2D => VertexLayout::Ui2D,
            PipelineKey::Skybox => VertexLayout::Skybox,
            PipelineKey::TextUi2D => VertexLayout::Ui2D,
            PipelineKey::Text3D => VertexLayout::Ui2D,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum TextureColorSpace{
    #[default]
    Srgb, // use converted pixels number, which are converted when sampling
    Linear, // use pixels number directly
}

#[derive(Copy, Debug, Clone, PartialEq, Eq)]
pub struct GraphicsPipeline {
    pub key: PipelineKey,
    pub layout: vk::PipelineLayout,
    pub pipeline: vk::Pipeline,

    // change
    pub transparent: bool,

    // vertex layout to use this pipeline
    pub vertex_layout: VertexLayout,
}

impl VulkanData {
    pub fn pipeline(&self, key: PipelineKey) -> &GraphicsPipeline {
        self.pipelines
            .iter()
            .find(|pipeline| pipeline.key == key)
            .expect("pipeline shoud exist")
    }
}

/// CPU-side material data passed from the engine to the renderer.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct RenderMaterial {
    pub base_color: cgmath::Vector4<f32>,
    pub base_color_texture: Option<TextureHandle>,
    pub metallic: f32,
    pub roughness: f32,
    pub metallic_roughness_texture: Option<TextureHandle>,
    pub normal_texture: Option<TextureHandle>,
    pub normal_scale: f32,
    pub emissive_color: cgmath::Vector3<f32>,
    pub emissive_strength: f32,
    pub emissive_texture: Option<TextureHandle>,
    pub occlusion_strength: f32,
    pub occlusion_texture: Option<TextureHandle>,
    pub alpha_mode: RenderAlphaMode,
    pub alpha_cutoff: f32,
    pub double_sided: bool,
    pub pipeline_key: PipelineKey,
}

impl RenderMaterial {
    /// Binding order shared by descriptor preparation and command recording.
    pub(crate) fn pbr_texture_key(&self) -> [TextureHandle; 5] {
        let fallback = TextureHandle(0);
        [
            self.base_color_texture.unwrap_or(fallback),
            self.metallic_roughness_texture.unwrap_or(fallback),
            self.emissive_texture.unwrap_or(fallback),
            self.occlusion_texture.unwrap_or(fallback), 
            // The shader must bypass normal mapping when normal_texture is None.
            self.normal_texture.unwrap_or(fallback),
        ]
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum RenderAlphaMode {
    Opaque,
    Mask,
    Blend,
}

#[derive(Clone, Debug)]
pub struct RenderItem {
    pub mesh_index: MeshHandle,
    pub matrix: Matrix4<f32>,
    pub material: RenderMaterial,
    pub is_visible: bool,
    pub draw_order: i32,
    pub skin_index: Option<usize>,
    pub morph_index: Option<usize>,
}

#[derive(Clone,Debug)]
pub struct TextRenderItem{
    pub mesh: MeshHandle,
    pub atlas_page: usize,
    pub transform: Transform,
    pub alpha: f32,
    pub color: [f32;4],
    pub pipeline_key: PipelineKey,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct RenderSkybox {
    pub mesh: MeshHandle,
    pub texture: SkyboxTextureHandle,
    pub is_visible: bool,
}

// Camera
#[derive(Clone, Debug)]
pub struct RenderCamera {
    pub position: cgmath::Vector3<f32>,
    pub target: cgmath::Vector3<f32>,
    pub up: cgmath::Vector3<f32>,
    pub fov_y: f32,
    pub near: f32,
    pub far: f32,
}

impl Default for RenderCamera {
    fn default() -> Self {
        Self {
            position: vec3(0.0, 0.0, -5.0),
            target: vec3(0.0, 0.0, 0.0),
            up: vec3(0.0, 1.0, 0.0),
            fov_y: 0.0,
            near: 0.0,
            far: 0.0,
        }
    }
}

/// World-space lights for one frame. Only the first count entries are active.
#[derive(Clone, Debug, Default)]
pub struct RenderLights {
    pub point_lights: [RenderPointLight; MAX_POINT_LIGHTS],
    pub spot_lights: [RenderSpotLight; MAX_SPOT_LIGHTS],
    pub point_count: usize,
    pub spot_count: usize,

    pub directional: Option<RenderDirectionalLight>,
    pub ambient: Option<RenderAmbientLight>,
}

#[derive(Clone, Copy, Debug)]
pub struct RenderPointLight {
    pub position: Vector3<f32>,
    pub color: Vector3<f32>,
    pub intensity: f32,
    pub range: f32,
}

impl Default for RenderPointLight {
    fn default() -> Self {
        Self {
            position: vec3(0.0, 0.0, 0.0),
            color: vec3(1.0, 1.0, 1.0),
            intensity: 1.0,
            range: 10.0,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct RenderSpotLight {
    pub position: Vector3<f32>,
    pub direction: Vector3<f32>,
    pub color: Vector3<f32>,
    pub intensity: f32,
    pub range: f32,
    /// Inner cone half-angle in degrees.
    pub inner_angle: f32,
    /// Outer cone half-angle in degrees.
    pub outer_angle: f32,
}

impl Default for RenderSpotLight {
    fn default() -> Self {
        Self {
            position: vec3(0.0, 0.0, 0.0),
            direction: vec3(1.0, 0.0, 0.0),
            color: vec3(1.0, 1.0, 1.0),
            intensity: 1.0,
            range: 10.0,
            inner_angle: 15.0,
            outer_angle: 25.0,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct RenderDirectionalLight {
    pub direction: Vector3<f32>,
    pub color: Vector3<f32>,
    pub intensity: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct RenderAmbientLight {
    pub color: Vector3<f32>,
    pub intensity: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct SkinningRange{
    pub offset: u32,
    pub count: u32,
}

pub struct SkinningBuffer{
    pub buffer: vk::Buffer,
    pub memory: vk::DeviceMemory,
    pub capacity: usize,
    pub ranges: Vec<SkinningRange>,
}


#[repr(C)]
pub struct MorphVertexData{
    pub position: [f32; 4],
    pub normal: [f32; 4],
    pub tangent: [f32; 4],
}

#[derive(Clone, Debug)]
pub struct MorphTargetBuffer{
    pub buffer: vk::Buffer,
    pub memory: vk::DeviceMemory,
    pub vertex_count: u32,
    pub target_count: u32,
}

#[derive(Clone, Copy, Debug)]
pub struct MorphWeightRange{
    pub offset: u32, // dynamic offset
    pub size: vk::DeviceSize,
}

#[derive(Clone, Debug)]
pub struct MorphWeightBuffer{
    pub buffer: vk::Buffer,
    pub memory: vk::DeviceMemory,
    pub capacity: usize,
    pub generation: u64,
    pub ranges: Vec<Option<MorphWeightRange>>,
}

#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct MorphWeightHeader{
    pub vertex_count: u32,
    pub target_count: u32,
    pub padding: [u32; 2],
}
