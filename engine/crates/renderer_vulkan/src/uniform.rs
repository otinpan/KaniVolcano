use anyhow::Result;
use cgmath::{Deg, point3};
use std::mem::size_of;
use std::ptr::copy_nonoverlapping as memcpy;
use vulkanalia::prelude::v1_0::*;

use super::VulkanRenderer;
use super::buffer::create_buffer;
use super::types::{MaterialDescriptor, RenderLights, TextureHandle, VulkanData};

type Mat4 = cgmath::Matrix4<f32>;

pub const MAX_POINT_LIGHTS: usize = 8;
pub const MAX_SPOT_LIGHTS: usize = 8;

#[repr(C)]
#[derive(Copy, Clone, Debug)]
struct UniformBufferObject {
    view: Mat4,
    proj: Mat4,
}

#[repr(C)]
#[derive(Copy, Clone, Debug, Default)]
pub struct LightUniformBufferObject {
    pub direction: [f32; 4],
    pub color: [f32; 4],
    pub ambient: [f32; 4],

    pub light_params: [f32; 4], // x = spot light count, y = point light count

    pub point_light_positions: [[f32; 4]; MAX_POINT_LIGHTS],
    pub point_light_colors: [[f32; 4]; MAX_POINT_LIGHTS],

    pub spot_light_positions: [[f32; 4]; MAX_SPOT_LIGHTS],
    pub spot_light_directions: [[f32; 4]; MAX_SPOT_LIGHTS],
    pub spot_light_colors: [[f32; 4]; MAX_SPOT_LIGHTS],
    pub spot_light_cone_params: [[f32; 4]; MAX_SPOT_LIGHTS],
}

pub unsafe fn create_global_descriptor_set_layout(
    device: &Device,
    data: &mut VulkanData,
) -> Result<()> {
    let ubo_binding = vk::DescriptorSetLayoutBinding::builder()
        .binding(0)
        .descriptor_type(vk::DescriptorType::UNIFORM_BUFFER)
        .descriptor_count(1)
        .stage_flags(vk::ShaderStageFlags::VERTEX);

    let bindings = &[ubo_binding];
    let info = vk::DescriptorSetLayoutCreateInfo::builder().bindings(bindings);

    data.global_descriptor_set_layout = device.create_descriptor_set_layout(&info, None)?;

    Ok(())
}

pub unsafe fn create_skinning_descriptor_set_layout(
    device: &Device,
    data: &mut VulkanData,
) -> Result<()> {
    let binding = vk::DescriptorSetLayoutBinding::builder()
        .binding(0)
        .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
        .descriptor_count(1)
        .stage_flags(vk::ShaderStageFlags::VERTEX);

    let bindings = &[binding];
    let info = vk::DescriptorSetLayoutCreateInfo::builder().bindings(bindings);
    data.skinning_descriptor_set_layout = device.create_descriptor_set_layout(&info, None)?;
    Ok(())
}

pub unsafe fn create_morph_descriptor_set_layout(
    device: &Device,
    data: &mut VulkanData,
) -> Result<()>{
    let bindings = &[
        // Fixed per-mesh target deltas.
        // binding0: target SSBO
        vk::DescriptorSetLayoutBinding::builder()
            .binding(0)
            .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
            .descriptor_count(1)
            .stage_flags(vk::ShaderStageFlags::VERTEX),
        // Per-draw header and weights, selected by a dynamic byte offset.
        // binding1: header + weights SSBO
        vk::DescriptorSetLayoutBinding::builder()
            .binding(1)
            .descriptor_type(vk::DescriptorType::STORAGE_BUFFER_DYNAMIC)
            .descriptor_count(1)
            .stage_flags(vk::ShaderStageFlags::VERTEX),
    ];
    let info = vk::DescriptorSetLayoutCreateInfo::builder().bindings(bindings);
    data.morph_descriptor_set_layout = device.create_descriptor_set_layout(&info, None)?;
    Ok(())
}

pub unsafe fn create_pbr_descriptor_set_layout(device: &Device, data: &mut VulkanData) -> Result<()>{
    let bindings=[
        vk::DescriptorSetLayoutBinding::builder()
            .binding(0)
            .descriptor_type(vk::DescriptorType::UNIFORM_BUFFER)
            .descriptor_count(1)
            .stage_flags(vk::ShaderStageFlags::VERTEX),
        vk::DescriptorSetLayoutBinding::builder()
            .binding(1)
            .descriptor_type(vk::DescriptorType::UNIFORM_BUFFER)
            .descriptor_count(1)
            .stage_flags(vk::ShaderStageFlags::FRAGMENT),
    ];

    let info=vk::DescriptorSetLayoutCreateInfo::builder().bindings(&bindings);
    data.pbr_global_descriptor_set_layout=device.create_descriptor_set_layout(&info, None)?;

    Ok(())
}

pub unsafe fn create_material_descriptor_set_layout(
    device: &Device,
    data: &mut VulkanData,
) -> Result<()> {
    let sampler_binding = vk::DescriptorSetLayoutBinding::builder()
        .binding(0)
        .descriptor_type(vk::DescriptorType::COMBINED_IMAGE_SAMPLER)
        .descriptor_count(1)
        .stage_flags(vk::ShaderStageFlags::FRAGMENT);

    let bindings = &[sampler_binding];
    let info = vk::DescriptorSetLayoutCreateInfo::builder().bindings(bindings);

    data.material_descriptor_set_layout = device.create_descriptor_set_layout(&info, None)?;

    Ok(())
}

pub unsafe fn create_pbr_material_descriptor_set_layout(
    device: &Device,
    data: &mut VulkanData,
) -> Result<()> {
    let sampler_bindings: Vec<_> = (0..5).map(|binding| {
        vk::DescriptorSetLayoutBinding::builder()
            .binding(binding)
            .descriptor_type(vk::DescriptorType::COMBINED_IMAGE_SAMPLER)
            .descriptor_count(1)
            .stage_flags(vk::ShaderStageFlags::FRAGMENT)
    }).collect();
    let info = vk::DescriptorSetLayoutCreateInfo::builder().bindings(&sampler_bindings);
    data.pbr_material_descriptor_set_layout = device.create_descriptor_set_layout(&info, None)?;
    Ok(())
}

/// Creates one set per texture combination, in input order.
/// Bindings: base color, metallic-roughness, emissive, occlusion, normal.
/// The caller supplies valid fallback handles for absent textures and owns the pool
/// (which needs five combined image sampler descriptors per set).
pub unsafe fn create_pbr_material_descriptor_sets(
    device: &Device,
    data: &VulkanData,
    pool: vk::DescriptorPool,
    textures: &[[TextureHandle; 5]],
) -> Result<Vec<vk::DescriptorSet>> {
    if textures.is_empty() {
        return Ok(Vec::new());
    }
    anyhow::ensure!(
        pool != vk::DescriptorPool::null()
            && data.pbr_material_descriptor_set_layout != vk::DescriptorSetLayout::null()
            && data.texture_sampler != vk::Sampler::null(),
        "PBR material descriptor layout, pool and sampler must be created first"
    );
    for handles in textures {
        for handle in handles {
            anyhow::ensure!(
                data.textures.get(handle.0)
                    .and_then(Option::as_ref)
                    .is_some_and(|texture| texture.image_view != vk::ImageView::null()),
                "Invalid PBR texture handle: {}", handle.0
            );
        }
    }

    let layouts = vec![data.pbr_material_descriptor_set_layout; textures.len()];
    let info = vk::DescriptorSetAllocateInfo::builder()
        .descriptor_pool(pool)
        .set_layouts(&layouts);
    let sets = device.allocate_descriptor_sets(&info)?;
    for (&set, handles) in sets.iter().zip(textures) {
        for (binding, handle) in handles.iter().enumerate() {
            let image_infos = [vk::DescriptorImageInfo::builder()
                .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)
                .image_view(data.textures[handle.0].as_ref().expect("validated PBR texture").image_view)
                .sampler(data.texture_sampler)];
            let write = vk::WriteDescriptorSet::builder()
                .dst_set(set)
                .dst_binding(binding as u32)
                .descriptor_type(vk::DescriptorType::COMBINED_IMAGE_SAMPLER)
                .image_info(&image_infos);
            device.update_descriptor_sets(&[write], &[] as &[vk::CopyDescriptorSet]);
        }
    }
    Ok(sets)
}

pub unsafe fn create_light_descriptor_set_layout(
    device: &Device,
    data: &mut VulkanData,
) -> Result<()> {
    let light_binding = vk::DescriptorSetLayoutBinding::builder()
        .binding(0)
        .descriptor_type(vk::DescriptorType::UNIFORM_BUFFER)
        .descriptor_count(1)
        .stage_flags(vk::ShaderStageFlags::FRAGMENT);

    let bindings = &[light_binding];
    let info = vk::DescriptorSetLayoutCreateInfo::builder().bindings(bindings);

    data.light_descriptor_set_layout = device.create_descriptor_set_layout(&info, None)?;

    Ok(())
}

pub unsafe fn create_skybox_descriptor_set_layout(
    device: &Device,
    data: &mut VulkanData,
) -> Result<()> {
    let skybox_binding = vk::DescriptorSetLayoutBinding::builder()
        .binding(0)
        .descriptor_type(vk::DescriptorType::COMBINED_IMAGE_SAMPLER)
        .descriptor_count(1)
        .stage_flags(vk::ShaderStageFlags::FRAGMENT);

    let bindings = &[skybox_binding];
    let info = vk::DescriptorSetLayoutCreateInfo::builder().bindings(bindings);

    data.skybox_descriptor_set_layout = device.create_descriptor_set_layout(&info, None)?;

    Ok(())
}

// create pool to record descriptor_set
pub unsafe fn create_descriptor_pool(device: &Device, data: &mut VulkanData) -> Result<()> {
    // Global + light + PBR global (view/projection and camera position).
    let uniform_descriptor_count = data.swapchain_images.len() * 4;
    let skybox_descriptor_count = if data.skybox_textures.is_empty() {
        0
    } else {
        data.swapchain_images.len()
    };
    let max_sets = data.swapchain_images.len()
        + data.swapchain_images.len() // PBR global sets
        + data.swapchain_images.len()
        + skybox_descriptor_count;

    let ubo_size = vk::DescriptorPoolSize::builder()
        .type_(vk::DescriptorType::UNIFORM_BUFFER)
        .descriptor_count(uniform_descriptor_count as u32);

    let sampler_size = vk::DescriptorPoolSize::builder()
        .type_(vk::DescriptorType::COMBINED_IMAGE_SAMPLER)
        .descriptor_count(skybox_descriptor_count as u32);

    let sizes = [ubo_size, sampler_size];
    let pool_sizes = if skybox_descriptor_count == 0 { &sizes[..1] } else { &sizes[..] };
    let info = vk::DescriptorPoolCreateInfo::builder()
        .pool_sizes(pool_sizes)
        .max_sets(max_sets as u32);

    data.descriptor_pool = device.create_descriptor_pool(&info, None)?;

    Ok(())
}

/// Adds a pool for 128 single-texture material descriptor sets.
pub unsafe fn create_material_descriptor_pool(device: &Device, data: &mut VulkanData) -> Result<()> {
    const CAPACITY: u32 = 128;
    let sizes = [vk::DescriptorPoolSize::builder()
        .type_(vk::DescriptorType::COMBINED_IMAGE_SAMPLER)
        .descriptor_count(CAPACITY)];
    let info = vk::DescriptorPoolCreateInfo::builder()
        .flags(vk::DescriptorPoolCreateFlags::FREE_DESCRIPTOR_SET)
        .max_sets(CAPACITY)
        .pool_sizes(&sizes);
    let handle = device.create_descriptor_pool(&info, None)?;
    data.material_descirptor_pools.push(super::types::MaterialDescriptorPool {
        handle,
        capacity: CAPACITY,
        live_sets: 0,
    });
    Ok(())
}

// if image_index is updated from render function,
// uniform_buffer[index] is updated
// and then reflect shader via descriptor sets which is binding with pipeline
// uniform buffer <-> descriptor set <-> pipeline layout <-> pipeline <-> shader
pub unsafe fn create_global_descriptor_sets(device: &Device, data: &mut VulkanData) -> Result<()> {
    let layouts = vec![data.global_descriptor_set_layout; data.swapchain_images.len()];

    let info = vk::DescriptorSetAllocateInfo::builder()
        .descriptor_pool(data.descriptor_pool)
        .set_layouts(&layouts);

    data.global_descriptor_sets = device.allocate_descriptor_sets(&info)?;

    for i in 0..data.swapchain_images.len() {
        let buffer_info = vk::DescriptorBufferInfo::builder()
            .buffer(data.uniform_buffers[i])
            .offset(0)
            .range(size_of::<UniformBufferObject>() as u64);

        let buffer_infos = &[buffer_info];

        let ubo_write = vk::WriteDescriptorSet::builder()
            .dst_set(data.global_descriptor_sets[i])
            .dst_binding(0)
            .descriptor_type(vk::DescriptorType::UNIFORM_BUFFER)
            .buffer_info(buffer_infos);

        device.update_descriptor_sets(&[ubo_write], &[] as &[vk::CopyDescriptorSet]);
    }

    Ok(())
}

/// One storage-buffer descriptor per frame slot. Sets are freed with the pool.
pub unsafe fn create_skinning_descriptor_pool(device: &Device, data: &mut VulkanData) -> Result<()> {
    let count = super::MAX_FRAMES_IN_FLIGHT as u32;
    let sizes = [vk::DescriptorPoolSize::builder()
        .type_(vk::DescriptorType::STORAGE_BUFFER)
        .descriptor_count(count)];
    let info = vk::DescriptorPoolCreateInfo::builder()
        .pool_sizes(&sizes)
        .max_sets(count);
    data.skinning_descriptor_pool = device.create_descriptor_pool(&info, None)?;
    Ok(())
}

/// Allocate sets now; write buffer references after skinning buffers are created.
pub unsafe fn create_skinning_descriptor_sets(device: &Device, data: &mut VulkanData) -> Result<()> {
    let layouts = [data.skinning_descriptor_set_layout; super::MAX_FRAMES_IN_FLIGHT];
    let info = vk::DescriptorSetAllocateInfo::builder()
        .descriptor_pool(data.skinning_descriptor_pool)
        .set_layouts(&layouts);
    data.skinning_descriptor_sets = device.allocate_descriptor_sets(&info)?;
    Ok(())
}

/// Add a pool for 128 morph sets; freed sets can be reused for later meshes.
pub unsafe fn create_morph_descriptor_pool(device: &Device, data: &mut VulkanData) -> Result<()> {
    const CAPACITY: u32 = 128;
    let sizes = [
        vk::DescriptorPoolSize::builder().type_(vk::DescriptorType::STORAGE_BUFFER).descriptor_count(CAPACITY),
        vk::DescriptorPoolSize::builder().type_(vk::DescriptorType::STORAGE_BUFFER_DYNAMIC).descriptor_count(CAPACITY),
    ];
    let info = vk::DescriptorPoolCreateInfo::builder()
        .flags(vk::DescriptorPoolCreateFlags::FREE_DESCRIPTOR_SET)
        .pool_sizes(&sizes).max_sets(CAPACITY);
    let handle = device.create_descriptor_pool(&info, None)?;
    data.morph_descriptor_pools.push(super::types::MorphDescriptorPool {
        handle, capacity: CAPACITY, live_sets: 0,
    });
    Ok(())
}

/// Allocate only the requested mesh/frame slot. Buffer bindings are written by prepare.
pub unsafe fn create_morph_descriptor_sets(
    device: &Device, data: &mut VulkanData, mesh_index: usize, frame: usize,
) -> Result<()> {
    anyhow::ensure!(frame < super::MAX_FRAMES_IN_FLIGHT, "Invalid morph frame");
    anyhow::ensure!(!data.morph_descriptor_set_layout.is_null(), "Morph layout is not initialized");
    anyhow::ensure!(data.meshes.get(mesh_index).and_then(Option::as_ref)
        .is_some_and(|mesh| mesh.morph.is_some()), "Morph mesh not found");
    let index = mesh_index.checked_mul(super::MAX_FRAMES_IN_FLIGHT)
        .and_then(|index| index.checked_add(frame))
        .ok_or_else(|| anyhow::anyhow!("Morph descriptor index overflow"))?;
    if data.morph_descriptor_sets.len() <= index {
        data.morph_descriptor_sets.resize_with(index + 1, || None);
    }
    if data.morph_descriptor_sets[index].is_some() { return Ok(()); }
    let descriptor = allocate_morph_descriptor(device, data)?;
    data.morph_descriptor_sets[index] = Some(descriptor);
    Ok(())
}

/// Allocate one set, also used for the shared zero-morph descriptor.
pub unsafe fn allocate_morph_descriptor(
    device: &Device, data: &mut VulkanData,
) -> Result<super::types::MorphDescriptor> {
    let pool_index = match data.morph_descriptor_pools.iter().position(|p| p.live_sets < p.capacity) {
        Some(index) => index,
        None => {
            create_morph_descriptor_pool(device, data)?;
            data.morph_descriptor_pools.len() - 1
        }
    };
    let pool = &mut data.morph_descriptor_pools[pool_index];
    let layouts = [data.morph_descriptor_set_layout];
    let info = vk::DescriptorSetAllocateInfo::builder()
        .descriptor_pool(pool.handle).set_layouts(&layouts);
    let set = device.allocate_descriptor_sets(&info)?[0];
    pool.live_sets += 1;
    Ok(super::types::MorphDescriptor {
        set, pool_index, weight_buffer_generation: 0,
    })
}

/// Caller must establish GPU completion before releasing a mesh's sets.
pub unsafe fn free_morph_descriptor_sets(
    device: &Device, data: &mut VulkanData, mesh_index: usize,
) -> Result<()> {
    for frame in 0..super::MAX_FRAMES_IN_FLIGHT {
        let index = mesh_index * super::MAX_FRAMES_IN_FLIGHT + frame;
        let Some(Some(descriptor)) = data.morph_descriptor_sets.get(index) else { continue; };
        let pool = &mut data.morph_descriptor_pools[descriptor.pool_index];
        device.free_descriptor_sets(pool.handle, &[descriptor.set])?;
        pool.live_sets -= 1;
        data.morph_descriptor_sets[index] = None;
    }
    Ok(())
}

pub unsafe fn create_material_descriptor_sets(
    device: &Device,
    data: &mut VulkanData,
    first_texture_index: usize,
) -> Result<()> {
    anyhow::ensure!(
        first_texture_index <= data.textures.len()
            && first_texture_index == data.material_descriptor_sets.len(),
        "Material descriptors must be appended in texture order"
    );
    if first_texture_index == data.textures.len() { return Ok(()); }
    anyhow::ensure!(
        data.material_descriptor_set_layout != vk::DescriptorSetLayout::null()
            && data.texture_sampler != vk::Sampler::null()
            && data.textures[first_texture_index..].iter()
                .all(|texture| texture.as_ref().is_some_and(|texture| texture.image_view != vk::ImageView::null())),
        "Material descriptors require a layout, sampler and valid image views"
    );

    let initial_pool_count = data.material_descirptor_pools.len();
    let mut batches: Vec<(usize, Vec<vk::DescriptorSet>)> = Vec::new();
    let result = (|| -> Result<()> {
        let mut remaining = data.textures.len() - first_texture_index;
        let mut pool_index = 0;
        while remaining > 0 {
            // Scan each pool at most once during this call.
            while pool_index < data.material_descirptor_pools.len()
                && data.material_descirptor_pools[pool_index].live_sets
                    == data.material_descirptor_pools[pool_index].capacity
            {
                pool_index += 1;
            }
            if pool_index == data.material_descirptor_pools.len() {
                create_material_descriptor_pool(device, data)?;
            }
            let pool = &mut data.material_descirptor_pools[pool_index];
            let count = remaining.min((pool.capacity - pool.live_sets) as usize);
            let layouts = vec![data.material_descriptor_set_layout; count];
            let info = vk::DescriptorSetAllocateInfo::builder()
                .descriptor_pool(pool.handle)
                .set_layouts(&layouts);
            let sets = device.allocate_descriptor_sets(&info)?;
            pool.live_sets += count as u32;
            batches.push((pool_index, sets));
            remaining -= count;
            pool_index += 1;
        }
        Ok(())
    })();
    if let Err(error) = result {
        let mut cleanup_errors = Vec::new();
        for (pool_index, sets) in &batches {
            // New pools are destroyed wholesale below.
            if *pool_index >= initial_pool_count { continue; }
            let pool = &mut data.material_descirptor_pools[*pool_index];
            match device.free_descriptor_sets(pool.handle, sets) {
                Ok(_) => pool.live_sets -= sets.len() as u32,
                // Keep the allocation counted until the pool is destroyed.
                Err(cleanup) => cleanup_errors.push(cleanup.to_string()),
            }
        }
        for pool in data.material_descirptor_pools.drain(initial_pool_count..) {
            device.destroy_descriptor_pool(pool.handle, None);
        }
        return Err(if cleanup_errors.is_empty() { error } else {
            error.context(format!("Material descriptor cleanup failed: {}", cleanup_errors.join("; ")))
        });
    }

    for (pool_index, sets) in batches {
        for set in sets {
            let index = data.material_descriptor_sets.len();
            let images = [vk::DescriptorImageInfo::builder()
                .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)
                .image_view(data.textures[index].as_ref().expect("validated material texture").image_view)
                .sampler(data.texture_sampler)];
            let write = vk::WriteDescriptorSet::builder()
                .dst_set(set)
                .dst_binding(0)
                .descriptor_type(vk::DescriptorType::COMBINED_IMAGE_SAMPLER)
                .image_info(&images);
            device.update_descriptor_sets(&[write], &[] as &[vk::CopyDescriptorSet]);
            data.material_descriptor_sets.push(Some(MaterialDescriptor { set, pool_index }));
        }
    }
    Ok(())
}


/// Requires an existing pool with room for one set and two UBO descriptors
/// per swapchain image, plus initialized view/projection and camera buffers.
pub unsafe fn create_pbr_global_descriptor_sets(
    device: &Device,
    data: &mut VulkanData,
) -> Result<()> {
    let image_count = data.swapchain_images.len();
    anyhow::ensure!(image_count > 0, "PBR descriptor sets require swapchain images");
    anyhow::ensure!(
        data.uniform_buffers.len() == image_count
            && data.pbr_camera_uniform_buffers.len() == image_count,
        "PBR descriptor sets require view/projection and camera buffers for every swapchain image"
    );
    anyhow::ensure!(
        data.pbr_global_descriptor_set_layout != vk::DescriptorSetLayout::null()
            && data.descriptor_pool != vk::DescriptorPool::null(),
        "PBR descriptor layout and pool must be created before allocating sets"
    );
    anyhow::ensure!(
        data.uniform_buffers.iter().chain(&data.pbr_camera_uniform_buffers)
            .all(|buffer| *buffer != vk::Buffer::null()),
        "PBR descriptor sets cannot reference null uniform buffers"
    );

    let layouts = vec![data.pbr_global_descriptor_set_layout; image_count];
    let info = vk::DescriptorSetAllocateInfo::builder()
        .descriptor_pool(data.descriptor_pool)
        .set_layouts(&layouts);
    let descriptor_sets = device.allocate_descriptor_sets(&info)?;

    for (i, &descriptor_set) in descriptor_sets.iter().enumerate() {
        let global_infos = [vk::DescriptorBufferInfo::builder()
            .buffer(data.uniform_buffers[i])
            .offset(0)
            .range(size_of::<UniformBufferObject>() as u64)];
        // CameraUniform.worldPosition is a GLSL vec4 (16 bytes).
        let camera_infos = [vk::DescriptorBufferInfo::builder()
            .buffer(data.pbr_camera_uniform_buffers[i])
            .offset(0)
            .range(size_of::<[f32; 4]>() as u64)];
        let writes = [
            vk::WriteDescriptorSet::builder()
                .dst_set(descriptor_set)
                .dst_binding(0)
                .descriptor_type(vk::DescriptorType::UNIFORM_BUFFER)
                .buffer_info(&global_infos),
            vk::WriteDescriptorSet::builder()
                .dst_set(descriptor_set)
                .dst_binding(1)
                .descriptor_type(vk::DescriptorType::UNIFORM_BUFFER)
                .buffer_info(&camera_infos),
        ];
        device.update_descriptor_sets(&writes, &[] as &[vk::CopyDescriptorSet]);
    }

    data.pbr_global_descriptor_sets = descriptor_sets;
    Ok(())
}

pub unsafe fn create_light_descriptor_sets(device: &Device, data: &mut VulkanData) -> Result<()> {
    let layouts = vec![data.light_descriptor_set_layout; data.swapchain_images.len()];

    let info = vk::DescriptorSetAllocateInfo::builder()
        .descriptor_pool(data.descriptor_pool)
        .set_layouts(&layouts);

    data.light_descriptor_sets = device.allocate_descriptor_sets(&info)?;

    for i in 0..data.swapchain_images.len() {
        let buffer_info = vk::DescriptorBufferInfo::builder()
            .buffer(data.light_uniform_buffers[i])
            .offset(0)
            .range(size_of::<LightUniformBufferObject>() as u64);

        let buffer_infos = &[buffer_info];

        let ubo_write = vk::WriteDescriptorSet::builder()
            .dst_set(data.light_descriptor_sets[i])
            .dst_binding(0)
            .descriptor_type(vk::DescriptorType::UNIFORM_BUFFER)
            .buffer_info(buffer_infos);

        device.update_descriptor_sets(&[ubo_write], &[] as &[vk::CopyDescriptorSet]);
    }

    Ok(())
}

pub unsafe fn create_skybox_descriptor_sets(device: &Device, data: &mut VulkanData) -> Result<()> {
    data.skybox_descriptor_sets.clear();

    if data.skybox_textures.is_empty() {
        return Ok(());
    }

    let layouts = vec![data.skybox_descriptor_set_layout; data.swapchain_images.len()];

    let info = vk::DescriptorSetAllocateInfo::builder()
        .descriptor_pool(data.descriptor_pool)
        .set_layouts(&layouts);

    data.skybox_descriptor_sets = device.allocate_descriptor_sets(&info)?;

    for i in 0..data.swapchain_images.len() {
        let skybox_texture_index = data.skybox.map(|skybox| skybox.texture.0).unwrap_or(0);
        let skybox_texture = data.skybox_textures[skybox_texture_index];
        let image_info = vk::DescriptorImageInfo::builder()
            .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)
            .image_view(skybox_texture.image_view)
            .sampler(data.texture_sampler);

        let image_infos = &[image_info];

        let sampler_write = vk::WriteDescriptorSet::builder()
            .dst_set(data.skybox_descriptor_sets[i])
            .dst_binding(0)
            .descriptor_type(vk::DescriptorType::COMBINED_IMAGE_SAMPLER)
            .image_info(image_infos);

        device.update_descriptor_sets(&[sampler_write], &[] as &[vk::CopyDescriptorSet]);
    }

    Ok(())
}

pub unsafe fn create_uniform_buffers(
    instance: &Instance,
    device: &Device,
    data: &mut VulkanData,
) -> Result<()> {
    data.uniform_buffers.clear();
    data.uniform_buffers_memory.clear();

    for _ in 0..data.swapchain_images.len() {
        let (uniform_buffer, uniform_buffer_memory) = create_buffer(
            instance,
            device,
            data,
            size_of::<UniformBufferObject>() as u64,
            vk::BufferUsageFlags::UNIFORM_BUFFER,
            vk::MemoryPropertyFlags::HOST_COHERENT | vk::MemoryPropertyFlags::HOST_VISIBLE,
        )?;

        data.uniform_buffers.push(uniform_buffer);
        data.uniform_buffers_memory.push(uniform_buffer_memory);
    }

    Ok(())
}

pub unsafe fn update_uniform_buffer(
    renderer: &mut VulkanRenderer,
    image_index: usize,
) -> Result<()> {
    // crate camera
    let camera = &renderer.data.camera;

    let view = Mat4::look_at_rh(
        point3(camera.position.x, camera.position.y, camera.position.z),
        point3(camera.target.x, camera.target.y, camera.target.z),
        camera.up,
    );

    #[rustfmt::skip]
    let correction=Mat4::new(
        1.0,0.0,0.0,0.0,
        0.0,-1.0,0.0,0.0,
        0.0,0.0,1.0/2.0,0.0,
        0.0,0.0,1.0/2.0,1.0,
    );

    // how to project
    // when far from camera, then objects are shown smaller.
    let proj = correction
        * cgmath::perspective(
            Deg(camera.fov_y),
            renderer.data.swapchain_extent.width as f32
                / renderer.data.swapchain_extent.height as f32,
            camera.near,
            camera.far,
        );

    let ubo = UniformBufferObject { view, proj };

    // map gpu memory
    let memory = renderer.device.map_memory(
        renderer.data.uniform_buffers_memory[image_index],
        0,
        size_of::<UniformBufferObject>() as u64,
        vk::MemoryMapFlags::empty(),
    )?;

    // copy ubo to memory
    memcpy(&ubo, memory.cast(), 1);

    // unmap gpu memory
    renderer
        .device
        .unmap_memory(renderer.data.uniform_buffers_memory[image_index]);
    Ok(())
}

pub unsafe fn create_pbr_camera_uniform_buffers(
    instance: &Instance,
    device: &Device,
    data: &mut VulkanData,
) -> Result<()> {
    anyhow::ensure!(
        data.pbr_camera_uniform_buffers.is_empty()
            && data.pbr_camera_uniform_buffers_memory.is_empty(),
        "PBR camera buffers must be destroyed before recreation"
    );
    for _ in 0..data.swapchain_images.len() {
        let allocation = create_buffer(
            instance,
            device,
            data,
            size_of::<[f32; 4]>() as u64,
            vk::BufferUsageFlags::UNIFORM_BUFFER,
            vk::MemoryPropertyFlags::HOST_COHERENT | vk::MemoryPropertyFlags::HOST_VISIBLE,
        );
        let (buffer, memory) = match allocation {
            Ok(allocation) => allocation,
            Err(error) => {
                for buffer in data.pbr_camera_uniform_buffers.drain(..) {
                    device.destroy_buffer(buffer, None);
                }
                for memory in data.pbr_camera_uniform_buffers_memory.drain(..) {
                    device.free_memory(memory, None);
                }
                return Err(error);
            }
        };
        data.pbr_camera_uniform_buffers.push(buffer);
        data.pbr_camera_uniform_buffers_memory.push(memory);
    }
    Ok(())
}

/// Call after waiting for this swapchain image's in-flight fence.
pub unsafe fn update_pbr_camera_uniform_buffer(
    renderer: &mut VulkanRenderer,
    image_index: usize,
) -> Result<()> {
    let position = renderer.data.camera.position;
    // Matches CameraUniform.worldPosition (vec4) in pbr3d.frag.
    let camera_data = [position.x, position.y, position.z, 1.0];
    let memory_handle = *renderer.data.pbr_camera_uniform_buffers_memory
        .get(image_index)
        .ok_or_else(|| anyhow::anyhow!("PBR camera buffer missing for image {image_index}"))?;
    let memory = renderer.device.map_memory(
        memory_handle,
        0,
        size_of::<[f32; 4]>() as u64,
        vk::MemoryMapFlags::empty(),
    )?;
    memcpy(camera_data.as_ptr(), memory.cast::<f32>(), camera_data.len());
    renderer.device.unmap_memory(memory_handle);
    Ok(())
}

pub unsafe fn create_light_uniform_buffers(
    instance: &Instance,
    device: &Device,
    data: &mut VulkanData,
) -> Result<()> {
    data.light_uniform_buffers.clear();
    data.light_uniform_buffers_memory.clear();

    for _ in 0..data.swapchain_images.len() {
        let (light_uniform_buffer, light_uniform_buffer_memory) = create_buffer(
            instance,
            device,
            data,
            size_of::<LightUniformBufferObject>() as u64,
            vk::BufferUsageFlags::UNIFORM_BUFFER,
            vk::MemoryPropertyFlags::HOST_COHERENT | vk::MemoryPropertyFlags::HOST_VISIBLE,
        )?;

        data.light_uniform_buffers.push(light_uniform_buffer);
        data.light_uniform_buffers_memory
            .push(light_uniform_buffer_memory);
    }

    Ok(())
}

impl From<&RenderLights> for LightUniformBufferObject {
    fn from(lights: &RenderLights) -> Self {
        let point_count = lights.point_count.min(MAX_POINT_LIGHTS);
        let spot_count = lights.spot_count.min(MAX_SPOT_LIGHTS);
        let mut ubo = Self {
            // Lit3D normalizes this direction even when the intensity is zero.
            direction: [1.0, 0.0, 0.0, 0.0],
            ambient: [0.1, 0.1, 0.1, 1.0],
            light_params: [spot_count as f32, point_count as f32, 0.0, 0.0],
            ..Self::default()
        };
        if let Some(light) = lights.directional {
            ubo.direction = light.direction.extend(0.0).into();
            ubo.color = light.color.extend(light.intensity).into();
        }
        if let Some(light) = lights.ambient {
            ubo.ambient = light.color.extend(light.intensity).into();
        }
        for (i, light) in lights.point_lights[..point_count].iter().enumerate() {
            ubo.point_light_positions[i] = light.position.extend(light.range).into();
            ubo.point_light_colors[i] = light.color.extend(light.intensity).into();
        }
        for (i, light) in lights.spot_lights[..spot_count].iter().enumerate() {
            ubo.spot_light_positions[i] = light.position.extend(light.range).into();
            ubo.spot_light_directions[i] = light.direction.extend(0.0).into();
            ubo.spot_light_colors[i] = light.color.extend(light.intensity).into();
            ubo.spot_light_cone_params[i] = [
                light.inner_angle.to_radians().cos(),
                light.outer_angle.to_radians().cos(),
                0.0,
                0.0,
            ];
        }
        ubo
    }
}

#[cfg(test)]
#[test]
fn light_uniform_packs_counts_range_intensity_and_cone() {
    let mut lights = RenderLights {
        point_count: MAX_POINT_LIGHTS + 1,
        spot_count: 1,
        ..Default::default()
    };
    lights.point_lights[0].range = 6.0;
    lights.point_lights[0].intensity = 2.0;
    lights.spot_lights[0].inner_angle = 0.0;
    lights.spot_lights[0].outer_angle = 60.0;
    let ubo = LightUniformBufferObject::from(&lights);
    assert_eq!(ubo.light_params, [1.0, MAX_POINT_LIGHTS as f32, 0.0, 0.0]);
    assert_eq!(ubo.point_light_positions[0][3], 6.0);
    assert_eq!(ubo.point_light_colors[0][3], 2.0);
    assert_eq!(ubo.spot_light_cone_params[0][0], 1.0);
    assert!((ubo.spot_light_cone_params[0][1] - 0.5).abs() < 1e-6);
}

pub unsafe fn update_light_uniform_buffer(
    renderer: &mut VulkanRenderer,
    image_index: usize,
) -> Result<()> {
    let light = LightUniformBufferObject::from(&renderer.data.lights);

    let memory = renderer.device.map_memory(
        renderer.data.light_uniform_buffers_memory[image_index],
        0,
        size_of::<LightUniformBufferObject>() as u64,
        vk::MemoryMapFlags::empty(),
    )?;

    memcpy(&light, memory.cast(), 1);

    renderer
        .device
        .unmap_memory(renderer.data.light_uniform_buffers_memory[image_index]);

    Ok(())
}

