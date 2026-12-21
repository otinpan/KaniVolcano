#![allow(
    dead_code,
    unsafe_op_in_unsafe_fn,
    unused_imports,
    unused_variables,
    clippy::too_many_arguments,
    clippy::unnecessary_wraps
)]

mod buffer;
mod command;
mod device;
mod image;
mod index;
mod instance;
mod mesh;
mod model;
mod pipeline;
mod swapchain;
mod sync;
mod types;
mod uniform;
mod vertex;
mod text;
mod text_buffers;
#[cfg(all(test, target_os = "windows"))]
mod text_gpu_tests;

use anyhow::{Result, anyhow};
use cgmath::Matrix4;
use kani_volcano_math::Transform;
use kani_volcano_text::{LoadedFont, GlyphAtlas, TextSystem};
use kani_volcano_animation::{
    ModelMesh, ModelImage, ModelMaterial, ModelTexture,
};
use std::mem::size_of;
use std::ptr::copy_nonoverlapping as memcpy;
use vulkanalia::prelude::v1_0::*;
use vulkanalia::vk::ExtDebugUtilsExtensionInstanceCommands;
use vulkanalia::vk::KhrSurfaceExtensionInstanceCommands;
use vulkanalia::vk::KhrSwapchainExtensionDeviceCommands;
use vulkanalia::window as vk_window;
use winit::window::Window;

use self::buffer::{copy_buffer, create_buffer};
use self::command::{create_command_buffers, create_command_pools, update_command_buffer};
use self::device::{create_logical_device, pick_physical_device};
use self::image::{
    create_black_skybox_texture, create_color_objects, create_depth_objects, create_skybox_texture,
    create_texture, create_texture_sampler, create_white_texture,
};
use self::instance::{VALIDATION_ENABLED, create_entry, create_instance};
use self::mesh::create_mesh;
pub use self::model::{MeshData, load_model_source, gltf_primitive_to_source};
pub use self::image::{DecodedTexture, decode_texture, decode_skybox_texture};
pub use self::model::{SourceMesh, SourceTopology};
use self::pipeline::{
    create_debug_line_pipeline, create_lit3d_pipeline, create_mesh3d_pipeline, create_render_pass,
    create_skybox_pipeline, create_transparent3d_pipeline, create_ui2d_pipeline, create_text_ui2d_pipeline,
    create_text_3d_pipeline, create_pbr3d_pipeline, create_skinned_pbr3d_pipeline,
};
use self::swapchain::{create_framebuffers, create_swapchain, create_swapchain_image_views};
use self::sync::{create_render_finished_semaphores, create_sync_objects};
use self::types::{Mesh, PbrMaterialDescriptor, RenderSkybox, VulkanData};
pub use self::types::{
    MeshHandle, PipelineKey, RenderCamera, RenderLights, RenderItem, RenderMaterial, RenderAlphaMode, SkyboxTextureHandle, TextureHandle,
    RenderAmbientLight, RenderDirectionalLight, RenderPointLight, RenderSpotLight,
    TextRenderItem, TextureColorSpace, GltfTextureHandle, SkinningBuffer, SkinningRange, MorphVertexData, MorphWeightBuffer,
    MorphWeightHeader, MorphWeightRange,
};
use self::uniform::{
    create_descriptor_pool, create_global_descriptor_set_layout, create_global_descriptor_sets,
    create_light_descriptor_set_layout, create_light_descriptor_sets, create_light_uniform_buffers,
    create_material_descriptor_set_layout,
    create_material_descriptor_sets,
    create_skybox_descriptor_set_layout, create_skybox_descriptor_sets, create_uniform_buffers,
    create_pbr_descriptor_set_layout, create_pbr_global_descriptor_sets,
    update_light_uniform_buffer, update_uniform_buffer,
    create_pbr_camera_uniform_buffers, update_pbr_camera_uniform_buffer,
};
pub use self::vertex::{
    DebugLineVertex, Lit3DVertex, Mesh3DVertex, SourceVertex, VertexLayout, SkinInfluence, 
    SkinnedVertex,
};
use self::text::{GpuGlyphAtlas};
pub use self::text::{GpuTextBatch, GpuTextMesh};

pub const MAX_FRAMES_IN_FLIGHT: usize = 2;
fn validate_decoded_texture(image: &DecodedTexture, layers: usize) -> Result<()> {
    let expected = (image.width as usize).checked_mul(image.height as usize)
        .and_then(|n| n.checked_mul(4)).and_then(|n| n.checked_mul(layers));
    anyhow::ensure!(image.width > 0 && image.height > 0 && expected == Some(image.pixels.len()),
        "invalid RGBA texture dimensions or pixel count");
    Ok(())
}
type Mat4 = Matrix4<f32>;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FontHandle(pub usize);

pub struct VulkanRenderer {
    entry: Entry,
    instance: Instance,
    pub data: VulkanData,
    device: Device,
    frame: usize,
    pub resized: bool,

    // text
    text_system: TextSystem,
    glyph_atlas: GlyphAtlas,
    gpu_glyph_atlas: GpuGlyphAtlas,
    text_buffers: text_buffers::TextBuffers,
    text_trace: bool,

    fonts: Vec<LoadedFont>,

    // skeletal animation
    skinning_buffers: Vec<SkinningBuffer>,
    morph_weight_buffers: Vec<MorphWeightBuffer>,
}

/// Requested sample count. Unsupported values are rejected by `set_msaa`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Msaa {
    X1,
    X2,
    X4,
    X8,
    X16,
    X32,
    X64,
}

impl Msaa {
    fn to_vk(self) -> vk::SampleCountFlags {
        match self {
            Self::X1 => vk::SampleCountFlags::_1,
            Self::X2 => vk::SampleCountFlags::_2,
            Self::X4 => vk::SampleCountFlags::_4,
            Self::X8 => vk::SampleCountFlags::_8,
            Self::X16 => vk::SampleCountFlags::_16,
            Self::X32 => vk::SampleCountFlags::_32,
            Self::X64 => vk::SampleCountFlags::_64,
        }
    }
}


impl VulkanRenderer {
    pub unsafe fn create(window: &Window) -> Result<Self> {
        let entry = create_entry()?;
        let mut data = VulkanData::default();
        let instance = create_instance(window, &entry, &mut data)?;
        data.surface = vk_window::create_surface(&instance, &window, &window)?;
        let text_system=TextSystem::default();
        let glyph_atlas=GlyphAtlas::new(1024,1024)?;
        let gpu_glyph_atlas=GpuGlyphAtlas::new();
        // device
        pick_physical_device(&instance, &mut data)?;
        let device = create_logical_device(&entry, &instance, &mut data)?;
        create_swapchain(window, &instance, &device, &mut data)?;
        create_swapchain_image_views(&device, &mut data)?;
        create_render_pass(&instance, &device, &mut data)?;
        create_global_descriptor_set_layout(&device, &mut data)?;
        create_pbr_descriptor_set_layout(&device, &mut data)?;
        create_material_descriptor_set_layout(&device, &mut data)?;
        uniform::create_pbr_material_descriptor_set_layout(&device, &mut data)?;
        create_light_descriptor_set_layout(&device, &mut data)?;
        create_skybox_descriptor_set_layout(&device, &mut data)?;
        uniform::create_skinning_descriptor_set_layout(&device, &mut data)?;
        uniform::create_morph_descriptor_set_layout(&device, &mut data)?;
        create_pipelines(&device, &mut data)?;
        create_command_pools(&instance, &device, &mut data)?;
        create_color_objects(&instance, &device, &mut data)?;
        create_depth_objects(&instance, &device, &mut data)?;
        create_framebuffers(&device, &mut data)?;
        create_texture_sampler(&device, &mut data)?;
        let white_texture = create_white_texture(&instance, &device, &mut data)?;
        data.textures.push(Some(white_texture));
        let black_skybox_texture = create_black_skybox_texture(&instance, &device, &mut data)?;
        data.skybox_textures.push(black_skybox_texture);
        create_uniform_buffers(&instance, &device, &mut data)?;
        create_pbr_camera_uniform_buffers(&instance, &device, &mut data)?;
        create_light_uniform_buffers(&instance, &device, &mut data)?;
        create_descriptor_pool(&device, &mut data)?;
        create_global_descriptor_sets(&device, &mut data)?;
        create_pbr_global_descriptor_sets(&device, &mut data)?;
        create_material_descriptor_sets(&device, &mut data, 0)?;
        create_light_descriptor_sets(&device, &mut data)?;
        create_skybox_descriptor_sets(&device, &mut data)?;
        uniform::create_skinning_descriptor_pool(&device, &mut data)?;
        uniform::create_skinning_descriptor_sets(&device, &mut data)?;
        create_command_buffers(&device, &mut data)?;
        create_sync_objects(&device, &mut data)?;
        Ok(Self {
            entry,
            instance,
            data,
            device,
            frame: 0,
            resized: false,
            text_system,
            glyph_atlas,
            gpu_glyph_atlas,
            text_buffers: text_buffers::TextBuffers::default(),
            text_trace: std::env::var_os("KANI_TEXT_TRACE").is_some(),
            fonts: Vec::new(),
            skinning_buffers: Vec::new(),
            morph_weight_buffers: Vec::new(),
        })
    }

    pub unsafe fn render(&mut self, window: &Window, skins: &[&[Matrix4<f32>]], weights: &[&[f32]]) -> Result<()> {
        anyhow::ensure!(self.data.render_objects.iter().all(|item|
            item.morph_index.is_none_or(|index| index < weights.len())),
            "Morph index out of range");
        anyhow::ensure!(self.data.render_objects.iter().all(|item|
            item.skin_index.is_none_or(|index| index < skins.len())),
            "RenderItem references missing skin data");
        if self.data.deferred_upload_cleanup.borrow().pending {
            self.device.device_wait_idle()?;
            buffer::drain_upload_cleanup(&self.device, &self.data);
        }
        // 1. wait for fence
        let in_flight_fence = self.data.in_flight_fences[self.frame];
        self.device
            .wait_for_fences(&[in_flight_fence], true, u64::MAX)?;
        self.upload_skinning_matrices(skins)?;
        self.upload_morph_weights(weights)?;
        self.prepare_morph_descriptors()?;
        self.text_buffers.completed(self.frame);
        self.text_buffers.trim(&self.device, &mut self.data);

        self.prepare_pbr_material_descriptors()?;

        // 2. When get swapchain image, then signal image_available_semaphore
        let result = self.device.acquire_next_image_khr(
            self.data.swapchain,
            u64::MAX,
            self.data.image_available_semaphores[self.frame],
            vk::Fence::null(),
        );

        // 3. if swapchain is invalid because changed window size,
        // recreate swapchain
        let (image_index, acquire_code) = match result {
            Ok((image_index, code)) => (image_index as usize, code),
            Err(vk::ErrorCode::OUT_OF_DATE_KHR) => return self.recreate_swapchain(window),
            Err(e) => return Err(anyhow!(e)),
        };

        // 4. if swapchain image is used wait fence
        let image_in_flight = self.data.images_in_flight[image_index];
        if !image_in_flight.is_null() {
            self.device
                .wait_for_fences(&[image_in_flight], true, u64::MAX)?;
        }

        // 5. record fence which use swapchain image
        self.data.images_in_flight[image_index] = in_flight_fence;

        // if image_index is updated from render function,
        // uniform_buffer[index] is updated
        // and then reflect shader via descriptor sets which is binding with pipeline
        // uniform buffer <-> descriptor set <-> pipeline layout <-> pipeline <-> shader
        update_command_buffer(self, image_index)?;
        update_uniform_buffer(self, image_index)?;
        update_pbr_camera_uniform_buffer(self, image_index)?;
        update_light_uniform_buffer(self, image_index)?;

        // 6. wait image_available_semaphores
        let wait_semaphores = &[self.data.image_available_semaphores[self.frame]];
        let wait_stages = &[vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT];
        // 7. copy using command buffer
        let command_buffers = &[self.data.command_buffers[image_index]];
        // Presentation can outlive the frame fence, so keep one signal
        // semaphore per swapchain image and only reuse it after that image is
        // acquired again.
        // 8. signal to render_finished_semaphore
        let signal_semaphores = &[self.data.render_finished_semaphores[image_index]];
        let submit_info = vk::SubmitInfo::builder()
            .wait_semaphores(wait_semaphores)
            .wait_dst_stage_mask(wait_stages)
            .command_buffers(command_buffers)
            .signal_semaphores(signal_semaphores);

        // 9. reset fence
        self.device.reset_fences(&[in_flight_fence])?;

        // 10. submit to graphics queue
        self.device
            .queue_submit(self.data.graphics_queue, &[submit_info], in_flight_fence)?;
        // Mark only successful submissions. Updates without a render never pin buffers.
        for item in &self.data.text_render_objects {
            self.text_buffers.submitted(item.mesh.index, self.frame);
        }
        for item in &self.data.render_objects {
            self.text_buffers.submitted(item.mesh_index.index, self.frame);
        }
        if let Some(skybox) = &self.data.skybox {
            self.text_buffers.submitted(skybox.mesh.index, self.frame);
        }

        let swapchains = &[self.data.swapchain];
        let image_indices = &[image_index as u32];

        // 11. present_queue wait for render_finished_semaphore
        let present_info = vk::PresentInfoKHR::builder()
            .wait_semaphores(signal_semaphores)
            .swapchains(swapchains)
            .image_indices(image_indices);

        // 12. presentation
        let result = self
            .device
            .queue_present_khr(self.data.present_queue, &present_info);
        // 13. if window is resized, recreate swapchain
        let changed = acquire_code == vk::SuccessCode::SUBOPTIMAL_KHR
            || result == Ok(vk::SuccessCode::SUBOPTIMAL_KHR)
            || result == Err(vk::ErrorCode::OUT_OF_DATE_KHR);
        if self.resized || changed {
            self.resized = false;
            self.recreate_swapchain(window)?;
        } else if let Err(e) = result {
            return Err(anyhow!(e));
        }

        self.frame = (self.frame + 1) % MAX_FRAMES_IN_FLIGHT;

        Ok(())
    }

    // load 3d mesh from model from designated path
    pub unsafe fn load_mesh3d_from_model(&mut self, path: &str) -> Result<MeshHandle> {
        let source = load_model_source(path)?;
        let mesh_data = source.to_mesh3d_data();

        self.load_mesh_from_data(mesh_data, VertexLayout::Mesh3D)
    }

    pub unsafe fn load_debug_line_from_model(&mut self, path: &str) -> Result<MeshHandle> {
        let source = load_model_source(path)?;
        let mesh_data = source.to_debugline_data();

        self.load_mesh_from_data(mesh_data, VertexLayout::DebugLine3D)
    }

    pub unsafe fn load_lit3d_from_model(&mut self, path: &str) -> Result<MeshHandle> {
        let source = load_model_source(path)?;
        let mesh_data = source.to_lit3d_data();

        self.load_mesh_from_data(mesh_data, VertexLayout::Lit3D)
    }

    pub unsafe fn load_meshes_from_gltf(&mut self, meshes: &[ModelMesh], skinned: &[bool]) -> Result<Vec<Vec<MeshHandle>>>{
        anyhow::ensure!(meshes.len() == skinned.len(), "Skin flag count must match mesh count");
        let mut mesh_handles=Vec::with_capacity(meshes.len());

        // record uploaded mesh to release when return error
        let mut uploaded=Vec::new();

        let result: Result<()> = (|| {
            for (mesh, &is_skinned) in meshes.iter().zip(skinned){
                let mut primitive_handles=Vec::with_capacity(mesh.primitives.len());

                for primitive in &mesh.primitives{
                    // converts ModelPrimitive into SourceMesh
                    // If there are no normals, create them here
                    let (source, morph_data): (SourceMesh, Vec<MorphVertexData>)=gltf_primitive_to_source(primitive)?;
                    // upload vertices and indices
                    let handle = if is_skinned {
                        self.load_mesh_from_data(source.to_skinned_data()?, VertexLayout::SkinnedVertex)?
                    } else {
                        self.load_mesh_from_data(source.to_lit3d_data(), VertexLayout::Lit3D)?
                    };

                    uploaded.push(handle);

                    if !primitive.targets.is_empty(){
                        self.upload_morph_targets(
                            handle,
                            &morph_data,
                            source.vertices.len(),
                            primitive.targets.len(),
                        )?;
                    }
                    primitive_handles.push(handle);
                }

                mesh_handles.push(primitive_handles);
            }

            Ok(())
        })();

        if let Err(error) = result{
            let mut cleanup_errors=Vec::new();

            for handle in uploaded.into_iter().rev(){
                if let Err(cleanup_error)=self.destroy_mesh(handle){
                    cleanup_errors.push(cleanup_error.to_string());
                }

            }

            if cleanup_errors.is_empty(){
                return Err(error);
            }

            return Err(error.context(format!(
                "GPU mesh cleanup alse faided: {}",
                cleanup_errors.join("; "),
            )));
        }

        Ok(mesh_handles)

    }

    pub unsafe fn load_texture(&mut self, path: &str) -> Result<TextureHandle> {
        self.load_texture_with_color_space(path, TextureColorSpace::Srgb)
    }

    pub unsafe fn load_texture_with_color_space(
        &mut self,
        path: &str,
        color_space: TextureColorSpace,
    ) -> Result<TextureHandle> {
        let decoded = decode_texture(path)?;
        self.upload_decoded_texture_with_color_space(&decoded, color_space)
    }

    // create gpu texture from pixels and register it to vulkan_renderer
    pub unsafe fn upload_decoded_texture(&mut self, image: &DecodedTexture) -> Result<TextureHandle> {
        let handles = self.upload_decoded_textures(std::slice::from_ref(image))?;
        Ok(handles[0])
    }

    /// Uploads required sRGB/linear variants using the shared linear/repeat sampler.
    /// Returned handles are indexed by glTF texture index, not image index.
    /// Textures sharing an image and color space share a handle.
    pub unsafe fn load_textures_from_gltf(
        &mut self,
        images: &[ModelImage],
        textures: &[ModelTexture],
        materials: &[ModelMaterial],
    ) -> Result<Vec<GltfTextureHandle>>{
        let prepared = image::prepare_gltf_textures(images, textures, materials)?;
        let requests: Vec<_> = prepared.uploads.iter()
            .map(|&(image, color_space)| (&prepared.images[&image], color_space))
            .collect();
        let uploaded = self.upload_decoded_textures_with_color_space(&requests)?;
        Ok(prepared.textures.iter().map(|indices| GltfTextureHandle {
            srgb: indices[0].map(|index| uploaded[index]),
            linear: indices[1].map(|index| uploaded[index]),
        }).collect())
    }

    /// Rolls back only the most recent, unpublished glTF texture batch.
    /// Call before any render items or PBR descriptors reference these handles.
    pub unsafe fn rollback_gltf_textures(&mut self, handles: &[GltfTextureHandle]) -> Result<()> {
        let mut indices: Vec<_> = handles.iter()
            .flat_map(|handle| [handle.srgb, handle.linear])
            .flatten().map(|handle| handle.0).collect();
        indices.sort_unstable();
        indices.dedup();
        let Some(&first) = indices.first() else { return Ok(()); };
        anyhow::ensure!(first > 0 && indices.iter().copied().eq(first..self.data.textures.len()),
            "Texture rollback requires the complete most recent batch");
        anyhow::ensure!(self.data.textures[first..].iter().all(Option::is_some),
            "Cannot roll back missing textures");
        anyhow::ensure!(!self.data.pbr_material_descriptor_sets.keys()
            .any(|key| key.iter().any(|handle| handle.0 >= first)),
            "Cannot roll back textures referenced by PBR descriptors");
        anyhow::ensure!(!self.data.render_objects.iter()
            .any(|item| item.material.pbr_texture_key().iter().any(|handle| handle.0 >= first)),
            "Cannot roll back textures referenced by render items");
        self.device.device_wait_idle()?;
        // Only this unpublished tail is freed; existing descriptor sets stay valid.
        while self.data.textures.len() > first {
            let index = self.data.textures.len() - 1;
            let descriptor = self.data.material_descriptor_sets.get(index)
                .and_then(Option::as_ref)
                .ok_or_else(|| anyhow!("Missing material descriptor for texture: {index}"))?;
            let pool = &mut self.data.material_descirptor_pools[descriptor.pool_index];
            self.device.free_descriptor_sets(
                pool.handle, &[descriptor.set],
            )?;
            pool.live_sets -= 1;
            self.data.material_descriptor_sets.pop();
            let texture = self.data.textures.pop().flatten().expect("validated texture batch");
            self.device.destroy_image_view(texture.image_view, None);
            self.device.destroy_image(texture.image, None);
            self.device.free_memory(texture.image_memory, None);
        }
        Ok(())
    }

    /// Uploads RGBA8 sRGB images using the shared batch upload path.
    pub unsafe fn upload_decoded_textures(
        &mut self,
        images: &[DecodedTexture],
    ) -> Result<Vec<TextureHandle>> {
        let requests: Vec<_> = images.iter()
            .map(|image| (image, TextureColorSpace::Srgb))
            .collect();
        self.upload_decoded_textures_with_color_space(&requests)
    }

    /// Uploads RGBA8 images with per-image color spaces in input order,
    /// allocating descriptors only for the appended textures.
    /// Validates the entire batch before allocating GPU resources.
    /// An empty batch performs no GPU work.
    pub unsafe fn upload_decoded_textures_with_color_space(
        &mut self,
        images: &[(&DecodedTexture, TextureColorSpace)],
    ) -> Result<Vec<TextureHandle>> {
        for &(image, _) in images {
            validate_decoded_texture(image, 1)?;
        }
        if images.is_empty() {
            return Ok(Vec::new());
        }
        // Create all images before exposing handles or rebuilding descriptors.
        let mut created = Vec::with_capacity(images.len());
        let first = self.data.textures.len();
        for &(decoded, color_space) in images {
            let result = image::create_texture_from_pixels_with_color_space(
                &self.instance, &self.device, &mut self.data,
                &decoded.pixels, decoded.width, decoded.height, color_space,
            );
            match result {
                Ok(texture) => {
                    created.push(texture);
                }
                Err(error) => {
                    // Completed uploads have finished their transfer commands.
                    for texture in created {
                        self.device.destroy_image_view(texture.image_view, None);
                        self.device.destroy_image(texture.image, None);
                        self.device.free_memory(texture.image_memory, None);
                    }
                    return Err(error);
                }
            }
        }
        self.data.textures.extend(created.into_iter().map(Some));
        if let Err(error) = create_material_descriptor_sets(&self.device, &mut self.data, first) {
            // Uploads have completed; failed descriptor allocation leaves existing sets intact.
            for texture in self.data.textures.drain(first..).flatten() {
                self.device.destroy_image_view(texture.image_view, None);
                self.device.destroy_image(texture.image, None);
                self.device.free_memory(texture.image_memory, None);
            }
            return Err(error);
        }
        Ok((first..self.data.textures.len()).map(TextureHandle).collect())
    }

    pub unsafe fn upload_decoded_texture_with_color_space(
        &mut self,
        decoded: &DecodedTexture,
        color_space: TextureColorSpace,
    ) -> Result<TextureHandle> {
        let handles = self.upload_decoded_textures_with_color_space(&[(decoded, color_space)])?;
        Ok(handles[0])
    }

    /// allocate SSBO and sent targets through staging buffer
    /// succeed -> Mesh.morph, fail -> destroy buffer
    unsafe fn upload_morph_targets(
        &mut self,
        mesh: MeshHandle,
        data: &[MorphVertexData],
        vertex_count: usize,
        target_count: usize,
    ) -> Result<()>{
        let slot = self.data.meshes.get(mesh.index).and_then(Option::as_ref)
            .ok_or_else(|| anyhow!("Mesh not found: {}", mesh.index))?;
        anyhow::ensure!(slot.vertex_layout == mesh.vertex_layout, "Mesh vertex layout mismatch");
        anyhow::ensure!(slot.morph.is_none(), "Mesh already has morph targets");
        anyhow::ensure!(vertex_count > 0 && target_count > 0, "Morph counts must be nonzero");
        anyhow::ensure!(vertex_count.checked_mul(target_count) == Some(data.len()),
            "Morph data count must match vertex count times target count");

        let vertex_count = u32::try_from(vertex_count)?;
        let target_count = u32::try_from(target_count)?;
        let size = data.len().checked_mul(size_of::<MorphVertexData>())
            .ok_or_else(|| anyhow!("Morph buffer size overflow"))? as vk::DeviceSize;
        let limits = self.instance.get_physical_device_properties(self.data.physical_device).limits;
        anyhow::ensure!(size <= limits.max_storage_buffer_range as u64,
            "Morph targets exceed storage buffer limits");

        // create staging buffer
        let (staging, staging_memory) = create_buffer(
            &self.instance, &self.device, &self.data, size,
            vk::BufferUsageFlags::TRANSFER_SRC,
            vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT,
        )?;

        let mut buffer = vk::Buffer::null();
        let mut memory = vk::DeviceMemory::null();
        // mapping cpu address space and get pointer
        let result = (|| -> Result<()> {
            let mapped = self.device.map_memory(staging_memory, 0, size, vk::MemoryMapFlags::empty())?;
            memcpy(data.as_ptr().cast::<u8>(), mapped.cast::<u8>(), size as usize);
            self.device.unmap_memory(staging_memory);

            // create SSBO to store morph targets
            (buffer, memory) = create_buffer(
                &self.instance, &self.device, &self.data, size,
                vk::BufferUsageFlags::STORAGE_BUFFER | vk::BufferUsageFlags::TRANSFER_DST,
                vk::MemoryPropertyFlags::DEVICE_LOCAL,
            )?;
            // copy data in staging to SSBO buffer
            copy_buffer(&self.device, &self.data, staging, buffer, size)
        })();
        // If upload completion is unknown, defer destruction until GPU completion.
        buffer::release_upload_buffer(&self.device, &self.data, staging, staging_memory);
        if let Err(error) = result {
            buffer::release_upload_buffer(&self.device, &self.data, buffer, memory);
            return Err(error);
        }
        self.data.meshes[mesh.index].as_mut().unwrap().morph = Some(types::MorphTargetBuffer {
            buffer, memory, vertex_count, target_count,
        });
        Ok(())
    }

    /// Called after this frame's fence and morph weight upload.
    unsafe fn prepare_morph_descriptors(&mut self) -> Result<()> {
        if self.data.morph_dummy_descriptor.is_none() && self.data.render_objects.iter().any(|item| {
            item.is_visible && matches!(item.material.pipeline_key, PipelineKey::Pbr3D | PipelineKey::SkinnedPbr3D)
                && self.data.meshes.get(item.mesh_index.index).and_then(Option::as_ref)
                    .is_some_and(|mesh| mesh.morph.is_none())
        }) {
            self.create_morph_dummy_descriptor()?;
        }
        let Some(frame) = self.morph_weight_buffers.get(self.frame) else { return Ok(()); };
        for (item_index, range) in frame.ranges.iter().enumerate() {
            let Some(range) = range else { continue; };
            let mesh_index = self.data.render_objects[item_index].mesh_index.index;
            uniform::create_morph_descriptor_sets(&self.device, &mut self.data, mesh_index, self.frame)?;
            let index = mesh_index * MAX_FRAMES_IN_FLIGHT + self.frame;
            let descriptor = self.data.morph_descriptor_sets[index].as_mut().unwrap();
            if descriptor.weight_buffer_generation == frame.generation { continue; }
            let morph = self.data.meshes[mesh_index].as_ref().unwrap().morph.as_ref().unwrap();

            let target_infos = [vk::DescriptorBufferInfo::builder()
                .buffer(morph.buffer).offset(0)
                .range(morph.vertex_count as u64 * morph.target_count as u64 * size_of::<MorphVertexData>() as u64)];
            let weight_infos = [vk::DescriptorBufferInfo::builder()
                .buffer(frame.buffer).offset(0).range(range.size)];

            let writes = [
                vk::WriteDescriptorSet::builder().dst_set(descriptor.set).dst_binding(0)
                    .descriptor_type(vk::DescriptorType::STORAGE_BUFFER).buffer_info(&target_infos),
                vk::WriteDescriptorSet::builder().dst_set(descriptor.set).dst_binding(1)
                    .descriptor_type(vk::DescriptorType::STORAGE_BUFFER_DYNAMIC).buffer_info(&weight_infos),
            ];
            let updates = if descriptor.weight_buffer_generation == 0 { &writes[..] } else { &writes[1..] };
            self.device.update_descriptor_sets(updates, &[] as &[vk::CopyDescriptorSet]);
            descriptor.weight_buffer_generation = frame.generation;
        }
        Ok(())
    }

    /// One immutable zero buffer/set serves every non-morph instance and frame.
    unsafe fn create_morph_dummy_descriptor(&mut self) -> Result<()> {
        let size = size_of::<MorphVertexData>() as vk::DeviceSize;
        let (buffer, memory) = create_buffer(&self.instance, &self.device, &self.data, size,
            vk::BufferUsageFlags::STORAGE_BUFFER,
            vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT)?;
        let result = (|| -> Result<types::MorphDescriptor> {
            let mapped = self.device.map_memory(memory, 0, size, vk::MemoryMapFlags::empty())?;
            // Both the target delta and MorphWeightHeader (including target_count) are zero.
            std::ptr::write_bytes(mapped.cast::<u8>(), 0, size as usize);
            self.device.unmap_memory(memory);
            let descriptor = uniform::allocate_morph_descriptor(&self.device, &mut self.data)?;
            let infos = [vk::DescriptorBufferInfo::builder().buffer(buffer).offset(0).range(size)];
            let writes = [
                vk::WriteDescriptorSet::builder().dst_set(descriptor.set).dst_binding(0)
                    .descriptor_type(vk::DescriptorType::STORAGE_BUFFER).buffer_info(&infos),
                vk::WriteDescriptorSet::builder().dst_set(descriptor.set).dst_binding(1)
                    .descriptor_type(vk::DescriptorType::STORAGE_BUFFER_DYNAMIC).buffer_info(&infos),
            ];
            self.device.update_descriptor_sets(&writes, &[] as &[vk::CopyDescriptorSet]);
            Ok(descriptor)
        })();
        match result {
            Ok(descriptor) => {
                self.data.morph_dummy_descriptor = Some(descriptor);
                self.data.morph_dummy_buffer = buffer;
                self.data.morph_dummy_memory = memory;
                Ok(())
            }
            Err(error) => {
                self.device.destroy_buffer(buffer, None);
                self.device.free_memory(memory, None);
                Err(error)
            }
        }
    }

    // Create pbr descriptor sets that not cached.
    unsafe fn prepare_pbr_material_descriptors(&mut self) -> Result<()> {
        let mut missing = std::collections::HashSet::new();
        for object in &self.data.render_objects {
            if !object.is_visible || !matches!(object.material.pipeline_key, PipelineKey::Pbr3D | PipelineKey::SkinnedPbr3D) {
                continue;
            }
            let key = object.material.pbr_texture_key();
            if !self.data.pbr_material_descriptor_sets.contains_key(&key) {
                missing.insert(key);
            }
        }
        if missing.is_empty() {
            return Ok(());
        }

        let textures: Vec<_> = missing.into_iter().collect();
        let count = u32::try_from(textures.len())?;
        let descriptor_count = count.checked_mul(5)
            .ok_or_else(|| anyhow!("Too many PBR material descriptors"))?;
        let sizes = [vk::DescriptorPoolSize::builder()
            .type_(vk::DescriptorType::COMBINED_IMAGE_SAMPLER)
            .descriptor_count(descriptor_count)];
        let info = vk::DescriptorPoolCreateInfo::builder()
            .max_sets(count)
            .flags(vk::DescriptorPoolCreateFlags::FREE_DESCRIPTOR_SET)
            .pool_sizes(&sizes);
        let pool = self.device.create_descriptor_pool(&info, None)?;
        let sets = match uniform::create_pbr_material_descriptor_sets(
            &self.device, &self.data, pool, &textures,
        ) {
            Ok(sets) => sets,
            Err(error) => {
                self.device.destroy_descriptor_pool(pool, None);
                return Err(error);
            }
        };
        let pool_index = self.data.pbr_material_descriptor_pools.len();
        self.data.pbr_material_descriptor_pools.push(pool);
        self.data.pbr_material_descriptor_sets.extend(
            textures.into_iter().zip(sets).map(|(key, set)| (key, PbrMaterialDescriptor { set, pool_index })),
        );
        Ok(())
    }

    pub unsafe fn load_skybox_texture(&mut self, paths: [&str; 6]) -> Result<SkyboxTextureHandle> {
        self.upload_decoded_skybox_texture(&decode_skybox_texture(paths)?)
    }

    pub unsafe fn upload_decoded_skybox_texture(&mut self, image: &DecodedTexture) -> Result<SkyboxTextureHandle> {
        validate_decoded_texture(image, 6)?;
        anyhow::ensure!(image.width == image.height, "skybox faces must be square");
        let texture = image::create_cubemap_texture_from_pixels(&self.instance, &self.device, &mut self.data,
            &image.pixels, image.width, image.height)?;

        let index = self.data.skybox_textures.len();
        self.data.skybox_textures.push(texture);

        if !self.data.descriptor_pool.is_null() && !self.data.uniform_buffers.is_empty() {
            self.device.device_wait_idle()?;
            self.device
                .destroy_descriptor_pool(self.data.descriptor_pool, None);

            self.data.global_descriptor_sets.clear();
            self.data.light_descriptor_sets.clear();
            self.data.skybox_descriptor_sets.clear();

            create_descriptor_pool(&self.device, &mut self.data)?;
            create_global_descriptor_sets(&self.device, &mut self.data)?;
            create_pbr_global_descriptor_sets(&self.device, &mut self.data)?;
            create_light_descriptor_sets(&self.device, &mut self.data)?;
            create_skybox_descriptor_sets(&self.device, &mut self.data)?;
        }

        Ok(SkyboxTextureHandle(index))
    }

    pub unsafe fn set_skybox(
        &mut self,
        mesh: MeshHandle,
        texture: SkyboxTextureHandle,
    ) -> Result<()> {
        if mesh.vertex_layout != VertexLayout::Skybox {
            return Err(anyhow!("Skybox mesh must use VertexLayout::Skybox."));
        }

        if self.data.skybox_textures.get(texture.0).is_none() {
            return Err(anyhow!("Skybox texture index out of range: {}", texture.0));
        }

        self.data.skybox = Some(RenderSkybox {
            mesh,
            texture,
            is_visible: true,
        });

        if !self.data.descriptor_pool.is_null() && !self.data.uniform_buffers.is_empty() {
            self.device.device_wait_idle()?;
            self.device
                .destroy_descriptor_pool(self.data.descriptor_pool, None);
            self.data.global_descriptor_sets.clear();
            self.data.light_descriptor_sets.clear();
            self.data.skybox_descriptor_sets.clear();
            create_descriptor_pool(&self.device, &mut self.data)?;
            create_global_descriptor_sets(&self.device, &mut self.data)?;
            create_pbr_global_descriptor_sets(&self.device, &mut self.data)?;
            create_light_descriptor_sets(&self.device, &mut self.data)?;
            create_skybox_descriptor_sets(&self.device, &mut self.data)?;
        }

        Ok(())
    }

    pub fn clear_skybox(&mut self) {
        self.data.skybox = None;
    }

    // load mesh for simple polygon i.e. triangle, rectangle ..
    pub unsafe fn load_mesh_from_vertices<V>(
        &mut self,
        vertices: Vec<V>,
        indices: Vec<u32>,
        vertex_layout: VertexLayout,
    ) -> Result<MeshHandle> {
        self.load_mesh_from_data(MeshData { vertices, indices }, vertex_layout)
    }

    pub unsafe fn update_mesh_from_data<V>(
        &mut self,
        mesh_handle: MeshHandle,
        mesh_data: MeshData<V>,
        vertex_layout: VertexLayout,
    ) -> Result<()> {
        if mesh_data.vertices.is_empty() || mesh_data.indices.is_empty() {
            return Err(anyhow!("Mesh vertices and indices must not be empty."));
        }

        let mesh_index = mesh_handle.index;
        let mesh = self
            .data
            .meshes
            .get(mesh_index)
            .ok_or_else(|| anyhow!("Mesh index out of range: {mesh_index}"))?
            .as_ref()
            .ok_or_else(|| anyhow!("Mesh slot is empty: {mesh_index}"))?;

        let vertex_buffer_size = (size_of::<V>() * mesh_data.vertices.len()) as vk::DeviceSize;
        let index_buffer_size = (size_of::<u32>() * mesh_data.indices.len()) as vk::DeviceSize;

        let can_reuse_buffers = mesh.vertex_layout == vertex_layout
            && mesh.vertex_buffer_size == vertex_buffer_size
            && mesh.index_buffer_size == index_buffer_size;

        if can_reuse_buffers {
            self.upload_to_buffer(mesh.vertex_buffer, &mesh_data.vertices)?;
            self.upload_to_buffer(mesh.index_buffer, &mesh_data.indices)?;

            let mesh = self.data.meshes[mesh_index]
                .as_mut()
                .ok_or_else(|| anyhow!("Mesh slot is empty: {mesh_index}"))?;
            mesh.index_count = mesh_data.indices.len() as u32;
        } else {
            let new_mesh = create_mesh(
                &self.instance,
                &self.device,
                &self.data,
                mesh_data,
                vertex_layout,
            )?;

            let ready = self.device.device_wait_idle().map_err(anyhow::Error::from)
                .and_then(|_| uniform::free_morph_descriptor_sets(&self.device, &mut self.data, mesh_index));
            if let Err(error) = ready {
                self.device.destroy_buffer(new_mesh.index_buffer, None);
                self.device.free_memory(new_mesh.index_buffer_memory, None);
                self.device.destroy_buffer(new_mesh.vertex_buffer, None);
                self.device.free_memory(new_mesh.vertex_buffer_memory, None);
                return Err(error);
            }

            // old mesh is released
            let old_mesh = self.data.meshes[mesh_index]
                .replace(new_mesh)
                .ok_or_else(|| anyhow!("Mesh slot is empty: {mesh_index}"))?;
            self.device.free_memory(old_mesh.index_buffer_memory, None);
            self.device.destroy_buffer(old_mesh.index_buffer, None);
            self.device.free_memory(old_mesh.vertex_buffer_memory, None);
            self.device.destroy_buffer(old_mesh.vertex_buffer, None);
            if let Some(morph) = old_mesh.morph {
                self.device.destroy_buffer(morph.buffer, None);
                self.device.free_memory(morph.memory, None);
            }
        }

        Ok(())
    }

    unsafe fn upload_to_buffer<T>(&self, destination: vk::Buffer, values: &[T]) -> Result<()> {
        let size = (size_of::<T>() * values.len()) as vk::DeviceSize;
        let (staging_buffer, staging_buffer_memory) = create_buffer(
            &self.instance,
            &self.device,
            &self.data,
            size,
            vk::BufferUsageFlags::TRANSFER_SRC,
            vk::MemoryPropertyFlags::HOST_COHERENT | vk::MemoryPropertyFlags::HOST_VISIBLE,
        )?;

        let memory =
            self.device
                .map_memory(staging_buffer_memory, 0, size, vk::MemoryMapFlags::empty())?;

        memcpy(values.as_ptr(), memory.cast(), values.len());
        self.device.unmap_memory(staging_buffer_memory);

        copy_buffer(&self.device, &self.data, staging_buffer, destination, size)?;

        self.device.destroy_buffer(staging_buffer, None);
        self.device.free_memory(staging_buffer_memory, None);

        Ok(())
    }

    pub unsafe fn load_mesh_from_data<V>(
        &mut self,
        mesh_data: MeshData<V>,
        vertex_layout: VertexLayout,
    ) -> Result<MeshHandle> {
        let mesh = create_mesh(
            &self.instance,
            &self.device,
            &self.data,
            mesh_data,
            vertex_layout,
        )?;
        self.data.meshes.push(Some(mesh));

        Ok(MeshHandle::new(self.data.meshes.len() - 1, vertex_layout))
    }

    pub unsafe fn destroy_mesh(&mut self, mesh_handle: MeshHandle) -> Result<()> {
        let mesh_index = mesh_handle.index;
        if self.text_buffers.owns(mesh_index) {
            anyhow::ensure!(mesh_handle.vertex_layout == VertexLayout::Ui2D,
                "text mesh must use Ui2D vertices");
            self.text_buffers.retire(mesh_index);
            self.text_buffers.trim(&self.device, &mut self.data);
            return Ok(());
        }
        let slot = self
            .data
            .meshes
            .get_mut(mesh_index)
            .ok_or_else(|| anyhow!("Mesh index out of range: {mesh_index}"))?;

        let Some(mesh) = slot.take() else {
            return Ok(());
        };

        if mesh.vertex_layout != mesh_handle.vertex_layout {
            *slot = Some(mesh);
            return Err(anyhow!(
                "MeshHandle vertex layout {:?} does not match mesh slot {:?}.",
                mesh_handle.vertex_layout,
                slot.as_ref().unwrap().vertex_layout
            ));
        }

        if let Err(error) = self.device.device_wait_idle() {
            *slot = Some(mesh);
            return Err(error.into());
        }
        if let Err(error) = uniform::free_morph_descriptor_sets(&self.device, &mut self.data, mesh_index) {
            self.data.meshes[mesh_index] = Some(mesh);
            return Err(error);
        }
        self.device.destroy_buffer(mesh.index_buffer, None);
        self.device.free_memory(mesh.index_buffer_memory, None);
        self.device.destroy_buffer(mesh.vertex_buffer, None);
        self.device.free_memory(mesh.vertex_buffer_memory, None);

        if let Some(morph) = mesh.morph {
            self.device.destroy_buffer(morph.buffer, None);
            self.device.free_memory(morph.memory, None);
        }
        Ok(())
    }

    /// Destroys a texture and all material descriptors referencing it.
    /// The caller must remove its references from render items before the next render.
    pub unsafe fn destroy_texture(&mut self, texture_handle: TextureHandle) -> Result<()> {
        let index = texture_handle.0;
        anyhow::ensure!(index != 0, "Cannot destroy the default white texture");
        let slot = self.data.textures.get(index)
            .ok_or_else(|| anyhow!("Texture index out of range: {index}"))?;
        if slot.is_none() {
            return Ok(());
        }

        // Do not change ownership until all previously submitted GPU work has finished.
        self.device.device_wait_idle()?;

        if let Some(descriptor) = self.data.material_descriptor_sets.get(index).and_then(Option::as_ref) {
            let pool = &mut self.data.material_descirptor_pools[descriptor.pool_index];
            anyhow::ensure!(pool.live_sets > 0, "Invalid material descriptor pool usage");
            self.device.free_descriptor_sets(pool.handle, &[descriptor.set])?;
            pool.live_sets -= 1;
            self.data.material_descriptor_sets[index] = None;
        }

        let keys: Vec<_> = self.data.pbr_material_descriptor_sets.keys()
            .filter(|key| key.contains(&texture_handle)).copied().collect();
        for key in keys {
            let descriptor = &self.data.pbr_material_descriptor_sets[&key];
            let pool = self.data.pbr_material_descriptor_pools[descriptor.pool_index];
            self.device.free_descriptor_sets(pool, &[descriptor.set])?;
            // Remove only successfully freed sets, so cleanup can be retried on error.
            self.data.pbr_material_descriptor_sets.remove(&key);
        }

        let texture = self.data.textures[index].take().expect("validated texture");
        self.device.destroy_image_view(texture.image_view, None);
        self.device.destroy_image(texture.image, None);
        self.device.free_memory(texture.image_memory, None);
        Ok(())
    }

    pub fn set_render_items(&mut self, render_items: Vec<RenderItem>) {
        self.data.render_objects = render_items;
    }

    pub fn set_text_render_items(&mut self, text_render_items: Vec<TextRenderItem>){
        self.data.text_render_objects=text_render_items;
    }

    pub fn clear_render_items(&mut self) {
        self.data.render_objects.clear();
    }

    pub fn set_camera(&mut self, camera: RenderCamera) {
        self.data.camera = camera;
    }

    pub fn set_lights(&mut self, lights: RenderLights) {
        self.data.lights = lights;
    }

    /// Returns the currently applied sample count.
    pub fn msaa(&self) -> Msaa {
        match self.data.msaa_samples {
            vk::SampleCountFlags::_1 => Msaa::X1,
            vk::SampleCountFlags::_2 => Msaa::X2,
            vk::SampleCountFlags::_4 => Msaa::X4,
            vk::SampleCountFlags::_8 => Msaa::X8,
            vk::SampleCountFlags::_16 => Msaa::X16,
            vk::SampleCountFlags::_32 => Msaa::X32,
            vk::SampleCountFlags::_64 => Msaa::X64,
            _ => unreachable!("renderer must have a valid MSAA sample count"),
        }
    }

    /// Changes MSAA synchronously between calls to `render`.
    /// Waits for the GPU; call only when the quality setting changes.
    /// X1 disables MSAA. Unsupported counts leave the renderer unchanged.
    pub fn set_msaa(&mut self, samples: Msaa) -> Result<()> {
        let samples = samples.to_vk();
        if samples == self.data.msaa_samples {
            return Ok(());
        }
        unsafe {
            let limits = self.instance
                .get_physical_device_properties(self.data.physical_device).limits;
            let supported = limits.framebuffer_color_sample_counts
                & limits.framebuffer_depth_sample_counts;
            anyhow::ensure!(supported.contains(samples), "unsupported MSAA sample count: {:?}", samples);
            let depth_format = image::get_depth_format(&self.instance, &self.data)?;
            for (format, usage) in [
                (self.data.swapchain_format, vk::ImageUsageFlags::COLOR_ATTACHMENT
                    | vk::ImageUsageFlags::TRANSIENT_ATTACHMENT),
                (depth_format, vk::ImageUsageFlags::DEPTH_STENCIL_ATTACHMENT),
            ] {
                let properties = self.instance.get_physical_device_image_format_properties(
                    self.data.physical_device, format, vk::ImageType::_2D,
                    vk::ImageTiling::OPTIMAL, usage, vk::ImageCreateFlags::empty(),
                )?;
                anyhow::ensure!(properties.sample_counts.contains(samples),
                    "MSAA sample count {:?} is unsupported for format {:?}", samples, format);
            }

            // Borrow only the creation context. The remaining handles belong to
            // this temporary set until it is committed below.
            let mut next = VulkanData {
                physical_device: self.data.physical_device,
                msaa_samples: samples,
                swapchain_format: self.data.swapchain_format,
                swapchain_extent: self.data.swapchain_extent,
                swapchain_image_views: self.data.swapchain_image_views.clone(),
                global_descriptor_set_layout: self.data.global_descriptor_set_layout,
                pbr_global_descriptor_set_layout: self.data.pbr_global_descriptor_set_layout,
                material_descriptor_set_layout: self.data.material_descriptor_set_layout,
                pbr_material_descriptor_set_layout: self.data.pbr_material_descriptor_set_layout,
                light_descriptor_set_layout: self.data.light_descriptor_set_layout,
                skybox_descriptor_set_layout: self.data.skybox_descriptor_set_layout,
                skinning_descriptor_set_layout: self.data.skinning_descriptor_set_layout,
                morph_descriptor_set_layout: self.data.morph_descriptor_set_layout,
                ..VulkanData::default()
            };
            self.device.device_wait_idle()?;
            let result = (|| -> Result<()> {
                create_render_pass(&self.instance, &self.device, &mut next)?;
                create_pipelines(&self.device, &mut next)?;
                create_color_objects(&self.instance, &self.device, &mut next)?;
                create_depth_objects(&self.instance, &self.device, &mut next)?;
                create_framebuffers(&self.device, &mut next)?;
                Ok(())
            })();
            if let Err(error) = result {
                destroy_render_targets(&self.device, &mut next);
                return Err(error);
            }
            // render() resets and records each image's command pool before use.
            macro_rules! swap_field {
                ($($field:ident),+ $(,)?) => { $(
                    std::mem::swap(&mut self.data.$field, &mut next.$field);
                )+ };
            }
            swap_field!(msaa_samples, render_pass, pipelines, framebuffers,
                color_image, color_image_memory, color_image_view,
                depth_image, depth_image_memory, depth_image_view);
            destroy_render_targets(&self.device, &mut next);
        }
        Ok(())
    }

    // font /////////////////////////////////////////////////////////////////////////////
    /* let data = std::fs::read(&path).context("failed to read font file")?;
    let font = system.load_font(data)?; */
    pub fn load_font(&mut self, bytes: Vec<u8>) -> Result<FontHandle>{
        let font=self.text_system.load_font(bytes)?;

        let handle=FontHandle(self.fonts.len());
        self.fonts.push(font);

        Ok(handle)
    }

    /// Lay out text, cache its glyphs, and upload its atlas and mesh.
    pub unsafe fn create_text_mesh(
        &mut self,
        font: FontHandle,
        content: &str,
        font_size: f32,
        line_height: f32,
    ) -> Result<GpuTextMesh> {
        let start = self.text_trace.then(std::time::Instant::now);
        let font = self.fonts.get(font.0)
            .ok_or_else(|| anyhow!("font handle not found"))?;
        let buffer = self.text_system.layout_text(font, content, font_size, line_height)?;
        let layout_done = start.map(|_| std::time::Instant::now());
        let mesh = kani_volcano_text::build_text_mesh(
            &mut self.text_system, &mut self.glyph_atlas, &buffer,
        )?;
        let glyph_done = start.map(|_| std::time::Instant::now());
        self.upload_text_atlas()?;
        let atlas_done = start.map(|_| std::time::Instant::now());
        let result = self.upload_text_mesh(&mesh);
        if let Some(start) = start {
            let layout = layout_done.unwrap();
            let glyph = glyph_done.unwrap();
            let atlas = atlas_done.unwrap();
            eprintln!("[kani_text] layout={:.3}ms glyph_mesh={:.3}ms atlas={:.3}ms mesh_write={:.3}ms batches={}",
                (layout-start).as_secs_f64()*1000.0, (glyph-layout).as_secs_f64()*1000.0,
                (atlas-glyph).as_secs_f64()*1000.0, atlas.elapsed().as_secs_f64()*1000.0,
                mesh.batches.len());
        }
        result
    }

    // send atlas map to gpu
    pub unsafe fn upload_text_atlas(&mut self) -> Result<()>{
        self.gpu_glyph_atlas.upload_dirty_pages(
            &self.instance,
            &self.device,
            &mut self.data,
            &mut self.glyph_atlas,
        )?;

        self.gpu_glyph_atlas.ensure_descriptors(
            &self.device, 
            &self.data
        )
    }

    // send meshes to gpu
    pub unsafe fn upload_text_mesh(
        &mut self,
        text_mesh: &kani_volcano_text::TextMesh,
    ) -> Result<GpuTextMesh> {
        use cgmath::{vec2, vec3};
        use crate::vertex::Ui2DVertex;

        let mut result = GpuTextMesh::default();

        for batch in &text_mesh.batches {
            if batch.vertices.is_empty() || batch.indices.is_empty() {
                continue;
            }

            let vertices: Vec<Ui2DVertex> = batch.vertices.iter()
                .map(|vertex| {
                    Ui2DVertex::new(
                        vec2(
                            vertex.position[0],
                            vertex.position[1],
                        ),
                        vec3(1.0, 1.0, 1.0),
                        vec2(vertex.uv[0], vertex.uv[1]),
                    )
                })
                .collect();

            let handle = match self.text_buffers.upload(
                &self.instance, &self.device, &mut self.data,
                &vertices, &batch.indices,
            ) {
                Ok(handle) => handle,
                Err(error) => {
                    for uploaded in &result.batches {
                        self.destroy_mesh(uploaded.mesh)?;
                    }
                    return Err(error);
                }
            };

            result.batches.push(GpuTextBatch {
                page: batch.page,
                mesh: handle,
            });
        }

        Ok(result)
    }

    pub unsafe fn destroy_text_mesh(&mut self, text_mesh: &mut GpuTextMesh) -> Result<()>{
        let start = self.text_trace.then(std::time::Instant::now);
        while let Some(batch) = text_mesh.batches.last(){
            self.destroy_mesh(batch.mesh)?;
            text_mesh.batches.pop();
        }
        if let Some(start) = start {
            eprintln!("[kani_text] retire={:.3}ms", start.elapsed().as_secs_f64()*1000.0);
        }

        Ok(())
    }

    unsafe fn recreate_swapchain(&mut self, window: &Window) -> Result<()> {
        self.device.device_wait_idle()?;
        self.destroy_swapchain();
        create_swapchain(window, &self.instance, &self.device, &mut self.data)?;
        create_swapchain_image_views(&self.device, &mut self.data)?;
        create_render_pass(&self.instance, &self.device, &mut self.data)?;
        create_pipelines(&self.device, &mut self.data)?;
        create_color_objects(&self.instance, &self.device, &mut self.data)?;
        create_depth_objects(&self.instance, &self.device, &mut self.data)?;
        create_framebuffers(&self.device, &mut self.data)?;
        create_uniform_buffers(&self.instance, &self.device, &mut self.data)?;
        create_pbr_camera_uniform_buffers(&self.instance, &self.device, &mut self.data)?;
        create_light_uniform_buffers(&self.instance, &self.device, &mut self.data)?;
        create_descriptor_pool(&self.device, &mut self.data)?;
        create_global_descriptor_sets(&self.device, &mut self.data)?;
        create_pbr_global_descriptor_sets(&self.device, &mut self.data)?;
        create_light_descriptor_sets(&self.device, &mut self.data)?;
        create_skybox_descriptor_sets(&self.device, &mut self.data)?;
        create_command_buffers(&self.device, &mut self.data)?;
        create_render_finished_semaphores(&self.device, &mut self.data)?;
        self.data.images_in_flight = vec![vk::Fence::null(); self.data.swapchain_images.len()];
        Ok(())
    }

    /// Caller must wait for the current frame's fence before updating its buffer.
    unsafe fn upload_skinning_matrices(&mut self, skins: &[&[Matrix4<f32>]]) -> Result<()> {
        let count = skins.iter().try_fold(0usize, |total, skin| {
            total.checked_add(skin.len()).ok_or_else(|| anyhow!("Skinning matrix count overflow"))
        })?;
        let matrix_size = std::mem::size_of::<Matrix4<f32>>();
        let bytes = count.checked_mul(matrix_size)
            .ok_or_else(|| anyhow!("Skinning buffer size overflow"))?;
        if self.skinning_buffers.is_empty() {
            self.skinning_buffers.resize_with(MAX_FRAMES_IN_FLIGHT, || SkinningBuffer {
                buffer: vk::Buffer::null(), memory: vk::DeviceMemory::null(),
                capacity: 0, ranges: Vec::new(),
            });
        }
        // get current frame buffer
        let frame = &mut self.skinning_buffers[self.frame];
        if count == 0 {
            frame.ranges.clear();
            frame.ranges.resize_with(skins.len(), || SkinningRange { offset: 0, count: 0 });
            return Ok(());
        }

        let grow = count > frame.capacity;
        let capacity = if grow {
            let limit = self.instance.get_physical_device_properties(self.data.physical_device)
                .limits.max_storage_buffer_range as usize / matrix_size;
            anyhow::ensure!(count <= limit && count <= u32::MAX as usize,
                "Skinning matrices exceed storage buffer limits");
            count.max(frame.capacity.saturating_mul(2).min(limit))
        } else {
            frame.capacity
        };
        // Reserve before mapping so writes below cannot allocate.
        frame.ranges.reserve(skins.len().saturating_sub(frame.ranges.len()));
        let (buffer, memory) = if grow {
            // Allocate a host-visible SSBO for skinning matrices.
            // Grow the buffer only when its capacity is insufficient.
            buffer::create_buffer(
                &self.instance, &self.device, &self.data,
                (capacity * matrix_size) as vk::DeviceSize,
                vk::BufferUsageFlags::STORAGE_BUFFER,
                vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT,
            )?
        } else {
            (frame.buffer, frame.memory)
        };
        // Get pointer of memory allocated in vkDeviceMemory
        let mapped = match self.device.map_memory(memory, 0, bytes as u64, vk::MemoryMapFlags::empty()) {
            Ok(mapped) => mapped,
            Err(error) => {
                if grow {
                    self.device.destroy_buffer(buffer, None);
                    self.device.free_memory(memory, None);
                }
                return Err(error.into());
            }
        };
        frame.ranges.clear();
        let mut offset = 0usize;
        for skin in skins {
            // Byte copies do not require Matrix4 alignment in mapped memory.
            std::ptr::copy_nonoverlapping(
                skin.as_ptr().cast::<u8>(), mapped.cast::<u8>().add(offset * matrix_size),
                skin.len() * matrix_size,
            );
            frame.ranges.push(SkinningRange { offset: offset as u32, count: skin.len() as u32 });
            offset += skin.len();
        }
        self.device.unmap_memory(memory);

        // Update the descriptor set only when the SSBO is reallocated.
        // The shader accesses the skinning matrices through this descriptor set.
        if grow {
            // This frame's fence has completed. Other frame sets remain unchanged.
            let buffer_infos = [vk::DescriptorBufferInfo::builder()
                .buffer(buffer)
                .offset(0)
                .range((capacity * matrix_size) as vk::DeviceSize)];
            let write = vk::WriteDescriptorSet::builder()
                .dst_set(self.data.skinning_descriptor_sets[self.frame])
                .dst_binding(0)
                .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                .buffer_info(&buffer_infos);
            self.device.update_descriptor_sets(&[write], &[] as &[vk::CopyDescriptorSet]);
            self.device.destroy_buffer(frame.buffer, None);
            self.device.free_memory(frame.memory, None);
            frame.buffer = buffer;
            frame.memory = memory;
            frame.capacity = capacity;
        }
        Ok(())
    }

    unsafe fn upload_morph_weights(&mut self, weights: &[&[f32]]) -> Result<()>{
        // render() has waited for this frame's fence before calling us.
        if self.morph_weight_buffers.is_empty() {
            self.morph_weight_buffers.resize_with(MAX_FRAMES_IN_FLIGHT, || MorphWeightBuffer {
                buffer: vk::Buffer::null(), memory: vk::DeviceMemory::null(),
                capacity: 0, generation: 0, ranges: Vec::new(),
            });
        }
        // get current frame buffer
        let frame = &mut self.morph_weight_buffers[self.frame];
        frame.ranges.clear();
        frame.ranges.resize(self.data.render_objects.len(), None);
        // get alignments of Dynamic Offset
        let limits = self.instance.get_physical_device_properties(self.data.physical_device).limits;
        let alignment = usize::try_from(limits.min_storage_buffer_offset_alignment)?.max(1);

        let header_size = size_of::<MorphWeightHeader>();
        let mut bytes = 0usize;
        // Plan and validate every range before allocating or mapping GPU memory.
        for (item, range) in self.data.render_objects.iter().zip(&mut frame.ranges) {
            if !item.is_visible { continue; }
            let Some(mesh) = self.data.meshes.get(item.mesh_index.index).and_then(Option::as_ref) else { continue; };
            let Some(morph) = &mesh.morph else { continue; };
            let values = item.morph_index.and_then(|index| weights.get(index))
                .ok_or_else(|| anyhow!("Missing weights for morph mesh"))?;

            anyhow::ensure!(values.len() == morph.target_count as usize,
                "Morph weight count must match target count");
            anyhow::ensure!(values.iter().all(|weight| weight.is_finite()), "Morph weights must be finite");
            let size = values.len().checked_mul(size_of::<f32>()).and_then(|size| size.checked_add(header_size))
                .ok_or_else(|| anyhow!("Morph weight size overflow"))?;
            anyhow::ensure!(size as u64 <= limits.max_storage_buffer_range as u64,
                "Morph weights exceed storage buffer range limit");
            
            let padding = (alignment - bytes % alignment) % alignment;
            let offset = bytes.checked_add(padding).ok_or_else(|| anyhow!("Morph weight offset overflow"))?;
            let dynamic_offset = u32::try_from(offset)?;
            bytes = offset.checked_add(size).ok_or_else(|| anyhow!("Morph weight buffer size overflow"))?;
            *range = Some(MorphWeightRange { offset: dynamic_offset, size: size as vk::DeviceSize });
        }
        if bytes == 0 { return Ok(()); }

        let grow = bytes > frame.capacity;
        let generation = if grow {
            frame.generation.checked_add(1).ok_or_else(|| anyhow!("Morph buffer generation overflow"))?
        } else { frame.generation };
        let capacity = if grow { bytes.max(frame.capacity.checked_mul(2).unwrap_or(bytes)) } else { frame.capacity };

        let (buffer, memory) = if grow {
            create_buffer(&self.instance, &self.device, &self.data, capacity as vk::DeviceSize,
                vk::BufferUsageFlags::STORAGE_BUFFER,
                vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT)?
        } else {
            (frame.buffer, frame.memory)
        };
        let mapped = match self.device.map_memory(memory, 0, bytes as vk::DeviceSize, vk::MemoryMapFlags::empty()) {
            Ok(mapped) => mapped.cast::<u8>(),
            Err(error) => {
                if grow {
                    self.device.destroy_buffer(buffer, None);
                    self.device.free_memory(memory, None);
                }
                return Err(error.into());
            }
        };
        for (item, range) in self.data.render_objects.iter().zip(&frame.ranges) {
            let Some(range) = range else { continue; };
            // All lookups and lengths were validated before mapping.
            let morph = self.data.meshes[item.mesh_index.index].as_ref().unwrap().morph.as_ref().unwrap();
            let values = weights[item.morph_index.unwrap()];
            let header = MorphWeightHeader {
                vertex_count: morph.vertex_count, target_count: morph.target_count, padding: [0; 2],
            };
            let destination = mapped.add(range.offset as usize);
            // MorphWeightHeader | Weights | padding
            memcpy((&header as *const MorphWeightHeader).cast::<u8>(), destination, header_size);
            memcpy(values.as_ptr().cast::<u8>(), destination.add(header_size), std::mem::size_of_val(values));
        }
        self.device.unmap_memory(memory);
        if grow {
            // Only this frame's sets can reference the old buffer; its fence has completed.
            // prepare_morph_descriptors refreshes each set before it is used again.
            self.device.destroy_buffer(frame.buffer, None);
            self.device.free_memory(frame.memory, None);
            frame.buffer = buffer;
            frame.memory = memory;
            frame.capacity = capacity;
            frame.generation = generation;
        }
        Ok(())
    }

    pub unsafe fn destroy(&mut self) {
        match self.device.device_wait_idle() {
            Ok(()) | Err(vk::ErrorCode::DEVICE_LOST) => {}
            Err(error) => {
                log::error!("Cannot safely destroy renderer before GPU completion: {error}");
                return;
            }
        }
        buffer::drain_upload_cleanup(&self.device, &self.data);

        self.destroy_swapchain();

        for pool in self.data.morph_descriptor_pools.drain(..) {
            self.device.destroy_descriptor_pool(pool.handle, None);
        }
        self.data.morph_descriptor_sets.clear();
        self.data.morph_dummy_descriptor = None;
        self.device.destroy_buffer(self.data.morph_dummy_buffer, None);
        self.device.free_memory(self.data.morph_dummy_memory, None);
        self.data.morph_dummy_buffer = vk::Buffer::null();
        self.data.morph_dummy_memory = vk::DeviceMemory::null();
        self.device.destroy_descriptor_set_layout(self.data.morph_descriptor_set_layout, None);
        self.data.morph_descriptor_set_layout = vk::DescriptorSetLayout::null();

        self.device.destroy_descriptor_pool(self.data.skinning_descriptor_pool, None);
        self.data.skinning_descriptor_pool = vk::DescriptorPool::null();
        self.data.skinning_descriptor_sets.clear();
        self.device.destroy_descriptor_set_layout(self.data.skinning_descriptor_set_layout, None);
        self.data.skinning_descriptor_set_layout = vk::DescriptorSetLayout::null();

        for frame in self.skinning_buffers.drain(..) {
            self.device.destroy_buffer(frame.buffer, None);
            self.device.free_memory(frame.memory, None);
        }
        for frame in self.morph_weight_buffers.drain(..) {
            self.device.destroy_buffer(frame.buffer, None);
            self.device.free_memory(frame.memory, None);
        }

        self.gpu_glyph_atlas.destroy(&self.device);

        for pool in self.data.pbr_material_descriptor_pools.drain(..) {
            self.device.destroy_descriptor_pool(pool, None);
        }
        self.data.pbr_material_descriptor_sets.clear();
        for pool in self.data.material_descirptor_pools.drain(..) {
            self.device.destroy_descriptor_pool(pool.handle, None);
        }
        self.data.material_descriptor_sets.clear();
        self.device.destroy_descriptor_set_layout(
            self.data.pbr_material_descriptor_set_layout, None,
        );

        self.data
            .command_pools
            .iter()
            .for_each(|p| self.device.destroy_command_pool(*p, None));

        self.device.destroy_sampler(self.data.texture_sampler, None);

        self.data.textures.drain(..).flatten().for_each(|texture| {
            self.device.destroy_image_view(texture.image_view, None);
            self.device.destroy_image(texture.image, None);
            self.device.free_memory(texture.image_memory, None);
        });
        self.data.skybox_textures.drain(..).for_each(|texture| {
            self.device.destroy_image_view(texture.image_view, None);
            self.device.destroy_image(texture.image, None);
            self.device.free_memory(texture.image_memory, None);
        });

        self.device
            .destroy_descriptor_set_layout(self.data.material_descriptor_set_layout, None);
        self.device
            .destroy_descriptor_set_layout(self.data.light_descriptor_set_layout, None);
        self.device
            .destroy_descriptor_set_layout(self.data.global_descriptor_set_layout, None);
        self.device
            .destroy_descriptor_set_layout(self.data.pbr_global_descriptor_set_layout, None);
        self.device
            .destroy_descriptor_set_layout(self.data.skybox_descriptor_set_layout, None);

        self.data
            .in_flight_fences
            .iter()
            .for_each(|f| self.device.destroy_fence(*f, None));
        self.data
            .render_finished_semaphores
            .iter()
            .for_each(|s| self.device.destroy_semaphore(*s, None));
        self.data
            .image_available_semaphores
            .iter()
            .for_each(|s| self.device.destroy_semaphore(*s, None));
        self.data.meshes.drain(..).flatten().for_each(|mesh| {
            self.device.free_memory(mesh.index_buffer_memory, None);
            self.device.destroy_buffer(mesh.index_buffer, None);
            self.device.free_memory(mesh.vertex_buffer_memory, None);
            self.device.destroy_buffer(mesh.vertex_buffer, None);
            if let Some(morph) = mesh.morph {
                self.device.destroy_buffer(morph.buffer, None);
                self.device.free_memory(morph.memory, None);
            }
        });
        self.device
            .destroy_command_pool(self.data.command_pool, None);
        self.device.destroy_device(None);
        self.instance.destroy_surface_khr(self.data.surface, None);

        if VALIDATION_ENABLED {
            self.instance
                .destroy_debug_utils_messenger_ext(self.data.messenger, None);
        }

        self.instance.destroy_instance(None);
    }

    unsafe fn destroy_swapchain(&mut self) {
        self.data.command_buffers.clear();
        self.device
            .destroy_descriptor_pool(self.data.descriptor_pool, None);
        self.data
            .uniform_buffers
            .drain(..)
            .for_each(|b| self.device.destroy_buffer(b, None));
        self.data
            .uniform_buffers_memory
            .drain(..)
            .for_each(|m| self.device.free_memory(m, None));
        self.data.global_descriptor_sets.clear();
        self.data.pbr_global_descriptor_sets.clear();
        self.data.pbr_camera_uniform_buffers.drain(..)
            .for_each(|buffer| self.device.destroy_buffer(buffer, None));
        self.data.pbr_camera_uniform_buffers_memory.drain(..)
            .for_each(|memory| self.device.free_memory(memory, None));
        self.data.light_descriptor_sets.clear();
        self.data.skybox_descriptor_sets.clear();
        self.data
            .light_uniform_buffers
            .drain(..)
            .for_each(|b| self.device.destroy_buffer(b, None));
        self.data
            .light_uniform_buffers_memory
            .drain(..)
            .for_each(|m| self.device.free_memory(m, None));
        self.data
            .render_finished_semaphores
            .drain(..)
            .for_each(|s| self.device.destroy_semaphore(s, None));
        self.data
            .framebuffers
            .drain(..)
            .for_each(|f| self.device.destroy_framebuffer(f, None));
        self.device
            .destroy_image_view(self.data.color_image_view, None);
        self.device.destroy_image(self.data.color_image, None);
        self.device.free_memory(self.data.color_image_memory, None);
        self.device
            .destroy_image_view(self.data.depth_image_view, None);
        self.device.destroy_image(self.data.depth_image, None);
        self.device.free_memory(self.data.depth_image_memory, None);
        self.data.pipelines.drain(..).for_each(|p| {
            self.device.destroy_pipeline(p.pipeline, None);
            self.device.destroy_pipeline_layout(p.layout, None);
        });
        self.device.destroy_render_pass(self.data.render_pass, None);
        self.data
            .swapchain_image_views
            .iter()
            .for_each(|v| self.device.destroy_image_view(*v, None));
        self.device.destroy_swapchain_khr(self.data.swapchain, None);
    }
}

unsafe fn create_pipelines(device: &Device, data: &mut VulkanData) -> Result<()> {
    create_mesh3d_pipeline(device, data)?;
    create_debug_line_pipeline(device, data)?;
    create_transparent3d_pipeline(device, data)?;
    create_lit3d_pipeline(device, data)?;
    create_ui2d_pipeline(device, data)?;
    create_text_ui2d_pipeline(device, data)?;
    create_text_3d_pipeline(device,data)?;
    create_skybox_pipeline(device, data)?;
    create_pbr3d_pipeline(device, data)?;
    create_skinned_pbr3d_pipeline(device, data)?;

    Ok(())
}

// Destroys only the owned MSAA-dependent resources, including partial builds.
unsafe fn destroy_render_targets(device: &Device, data: &mut VulkanData) {
    for framebuffer in data.framebuffers.drain(..) {
        device.destroy_framebuffer(framebuffer, None);
    }
    for pipeline in data.pipelines.drain(..) {
        device.destroy_pipeline(pipeline.pipeline, None);
        device.destroy_pipeline_layout(pipeline.layout, None);
    }
    device.destroy_render_pass(data.render_pass, None);
    device.destroy_image_view(data.color_image_view, None);
    device.destroy_image(data.color_image, None);
    device.free_memory(data.color_image_memory, None);
    device.destroy_image_view(data.depth_image_view, None);
    device.destroy_image(data.depth_image, None);
    device.free_memory(data.depth_image_memory, None);
}
