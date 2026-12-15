use super::VulkanRenderer;
use super::device::QueueFamilyIndices;
use super::types::{PipelineKey, RenderSkybox, VulkanData};
use super::vertex::VertexLayout;
use anyhow::{Result,anyhow};
use cgmath::{Deg, vec3};
use vulkanalia::prelude::v1_0::*;

type Mat4 = cgmath::Matrix4<f32>;

// Keep handles for every swapchain image, even when a lower index is acquired.
fn ensure_secondary_command_buffer_images(
    buffers: &mut Vec<Vec<vk::CommandBuffer>>,
    image_index: usize,
) {
    if buffers.len() <= image_index {
        buffers.resize_with(image_index + 1, Vec::new);
    }
}

#[repr(C)]
#[derive(Copy, Clone)]
struct FragmentPushConstants {
    material_color: [f32; 4],
    material_flags: [f32; 4],
}

// Matches pbr3d.frag at absolute offsets 64, 80 and 96.
#[repr(C)]
#[derive(Copy, Clone)]
struct PbrMaterialPushConstants {
    base_color: [f32; 4],
    material_params: [f32; 4],
    emissive: [f32; 4],
    normal_params: [f32; 4],
}

impl From<&super::types::RenderMaterial> for PbrMaterialPushConstants {
    fn from(material: &super::types::RenderMaterial) -> Self {
        Self {
            base_color: material.base_color.into(),
            material_params: [
                material.metallic,
                material.roughness,
                if material.base_color_texture.is_some() { 1.0 } else { 0.0 },
                material.occlusion_strength,
            ],
            emissive: [
                material.emissive_color.x,
                material.emissive_color.y,
                material.emissive_color.z,
                material.emissive_strength,
            ],
            normal_params: [
                material.normal_scale,
                if material.normal_texture.is_some() { 1.0 } else { 0.0 },
                0.0, 0.0,
            ],
        }
    }
}

// The raw byte upload requires exactly four contiguous vec4 values.
const _: () = {
    assert!(size_of::<PbrMaterialPushConstants>() == 64);
    assert!(std::mem::offset_of!(PbrMaterialPushConstants, base_color) == 0);
    assert!(std::mem::offset_of!(PbrMaterialPushConstants, material_params) == 16);
    assert!(std::mem::offset_of!(PbrMaterialPushConstants, emissive) == 32);
    assert!(std::mem::offset_of!(PbrMaterialPushConstants, normal_params) == 48);
};

#[repr(C)]
#[derive(Clone, Copy)]
struct TextPushConstants {
    transform: [[f32; 4]; 4],
    color: [f32; 4],
    viewport_size: [f32; 2],
    padding: [f32; 2],
}

impl TextPushConstants {
    fn new(item: &super::types::TextRenderItem, extent: vk::Extent2D) -> Self {
        Self {
            transform: item.transform.matrix().into(),
            // Color alpha and overall opacity are multiplied independently.
            color: [item.color[0], item.color[1], item.color[2], item.color[3] * item.alpha],
            viewport_size: [extent.width as f32, extent.height as f32],
            padding: [0.0; 2],
        }
    }
}


// command pool ////////////////////////////////////////////////////////////
// created command buffers are pushed into graphics queue in render()
// this command buffer is created at once
pub unsafe fn create_command_pools(
    instance: &Instance,
    device: &Device,
    data: &mut VulkanData,
) -> Result<()> {
    data.command_pool = create_command_pool(instance, device, data)?;

    let num_images = data.swapchain_images.len();
    for _ in 0..num_images {
        let command_pool = create_command_pool(instance, device, data)?;
        data.command_pools.push(command_pool);
    }
    Ok(())
}

unsafe fn create_command_pool(
    instance: &Instance,
    device: &Device,
    data: &mut VulkanData,
) -> Result<vk::CommandPool> {
    let indices = QueueFamilyIndices::get(instance, data, data.physical_device)?;

    let info = vk::CommandPoolCreateInfo::builder()
        .flags(vk::CommandPoolCreateFlags::TRANSIENT)
        .queue_family_index(indices.graphics);

    Ok(device.create_command_pool(&info, None)?)
}

// command buffer /////////////////////////////////////////////////////////////
pub unsafe fn create_command_buffers(device: &Device, data: &mut VulkanData) -> Result<()> {
    let num_images = data.swapchain_images.len();
    for image_index in 0..num_images {
        let allocate_info = vk::CommandBufferAllocateInfo::builder()
            .command_pool(data.command_pools[image_index])
            .level(vk::CommandBufferLevel::PRIMARY)
            .command_buffer_count(1);

        let command_buffer = device.allocate_command_buffers(&allocate_info)?[0];
        data.command_buffers.push(command_buffer);
    }

    data.secondary_command_buffers = vec![vec![]; data.swapchain_images.len()];
    Ok(())
}

// update command_buffer per frame
pub unsafe fn update_command_buffer(
    renderer: &mut VulkanRenderer,
    image_index: usize,
) -> Result<()> {
    // free memory to avoid memory leak
    let command_pool = renderer.data.command_pools[image_index];
    renderer
        .device
        .reset_command_pool(command_pool, vk::CommandPoolResetFlags::empty())?;
    // recreate command_buffer
    let command_buffer = renderer.data.command_buffers[image_index];

    // Commands
    let info =
        vk::CommandBufferBeginInfo::builder().flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT);
    renderer
        .device
        .begin_command_buffer(command_buffer, &info)?;

    let render_area = vk::Rect2D::builder()
        .offset(vk::Offset2D::default())
        .extent(renderer.data.swapchain_extent);

    let color_clear_value = vk::ClearValue {
        color: vk::ClearColorValue {
            float32: [0.0, 0.0, 0.0, 1.0],
        },
    };

    let depth_clear_value = vk::ClearValue {
        depth_stencil: vk::ClearDepthStencilValue {
            depth: 1.0,
            stencil: 0,
        },
    };

    let clear_values = &[color_clear_value, depth_clear_value];

    let info = vk::RenderPassBeginInfo::builder()
        .render_pass(renderer.data.render_pass)
        .framebuffer(renderer.data.framebuffers[image_index])
        .render_area(render_area)
        .clear_values(clear_values);

    renderer.device.cmd_begin_render_pass(
        command_buffer,
        &info,
        vk::SubpassContents::SECONDARY_COMMAND_BUFFERS,
    );

    let mut secondary_command_buffers = Vec::new();

    if let Some(skybox) = renderer.data.skybox {
        if skybox.is_visible
            && renderer.data.skybox_descriptor_sets.len() > image_index
            && renderer
                .data
                .meshes
                .get(skybox.mesh.index)
                .is_some_and(|slot| slot.is_some())
        {
            secondary_command_buffers.push(update_skybox_command_buffer(
                renderer,
                image_index,
                skybox,
            )?);
        }
    }

    for item in &renderer.data.text_render_objects {
        anyhow::ensure!(matches!(item.pipeline_key, PipelineKey::TextUi2D | PipelineKey::Text3D),
            "unsupported text pipeline: {:?}", item.pipeline_key);
    }
    let visible_indices = sorted_render_indices(&renderer.data);
    let (ui_indices, world_indices): (Vec<_>, Vec<_>) = visible_indices.into_iter()
        .partition(|&i| renderer.data.render_objects[i].material.pipeline_key == PipelineKey::Ui2D);
    secondary_command_buffers.extend(
        world_indices
            .into_iter()
            .map(|i| update_secondary_command_buffer(renderer, image_index, i))
            .collect::<Result<Vec<_>, _>>()?,
    );

    if renderer.data.text_render_objects.iter().any(|item| item.pipeline_key == PipelineKey::Text3D) {
        secondary_command_buffers.push(text_command_buffer(renderer, image_index, PipelineKey::Text3D)?);
    }
    secondary_command_buffers.extend(
        ui_indices.into_iter()
            .map(|i| update_secondary_command_buffer(renderer, image_index, i))
            .collect::<Result<Vec<_>>>()?,
    );
    if renderer.data.text_render_objects.iter().any(|item| item.pipeline_key == PipelineKey::TextUi2D) {
        secondary_command_buffers.push(text_command_buffer(renderer, image_index, PipelineKey::TextUi2D)?);
    }

    if !secondary_command_buffers.is_empty() {
        renderer
            .device
            .cmd_execute_commands(command_buffer, &secondary_command_buffers[..]);
    }
    renderer.device.cmd_end_render_pass(command_buffer);

    renderer.device.end_command_buffer(command_buffer)?;

    Ok(())
}

// Record one text pipeline, preserving batch order within that group.
unsafe fn text_command_buffer(
    renderer: &mut VulkanRenderer,
    image_index: usize,
    pipeline_key: PipelineKey,
) -> Result<vk::CommandBuffer> {
    let extent = renderer.data.swapchain_extent;
    anyhow::ensure!(extent.width > 0 && extent.height > 0, "text viewport is empty");
    let pipeline = renderer.data.pipelines.iter()
        .find(|pipeline| pipeline.key == pipeline_key)
        .copied()
        .ok_or_else(|| anyhow!("text pipeline not found: {:?}", pipeline_key))?;
    let world_text = pipeline_key == PipelineKey::Text3D;
    let camera_set = if world_text {
        Some(*renderer.data.global_descriptor_sets.get(image_index)
            .ok_or_else(|| anyhow!("text camera descriptor not found: {}", image_index))?)
    } else {
        None
    };

    // Resolve resources before beginning the secondary command buffer.
    let draws = renderer.data.text_render_objects.iter()
        .filter(|item| item.pipeline_key == pipeline_key).map(|item| {
        let mesh = renderer.data.meshes.get(item.mesh.index)
            .and_then(|slot| slot.as_ref())
            .ok_or_else(|| anyhow!("text mesh not found: {}", item.mesh.index))?;
        anyhow::ensure!(
            item.mesh.vertex_layout == VertexLayout::Ui2D
                && mesh.vertex_layout == VertexLayout::Ui2D,
            "text mesh must use Ui2D vertices"
        );
        let descriptor = renderer.gpu_glyph_atlas.descriptor_set(item.atlas_page)
            .ok_or_else(|| anyhow!("atlas descriptor not found: {}", item.atlas_page))?;
        Ok((mesh.vertex_buffer, mesh.index_buffer, mesh.index_count,
            descriptor, TextPushConstants::new(item, extent)))
    }).collect::<Result<Vec<_>>>()?;

    // Slot 0 is the skybox; ordinary objects use model_index + 1.
    // Separate slots prevent the UI recording from overwriting the 3D recording.
    let slot = renderer.data.render_objects.len() + if world_text { 1 } else { 2 };
    ensure_secondary_command_buffer_images(
        &mut renderer.data.secondary_command_buffers, image_index,
    );
    let buffers = &mut renderer.data.secondary_command_buffers[image_index];
    while buffers.len() <= slot {
        let allocation = vk::CommandBufferAllocateInfo::builder()
            .command_pool(renderer.data.command_pools[image_index])
            .level(vk::CommandBufferLevel::SECONDARY)
            .command_buffer_count(1);
        buffers.push(renderer.device.allocate_command_buffers(&allocation)?[0]);
    }
    let command_buffer = buffers[slot];
    let inheritance = vk::CommandBufferInheritanceInfo::builder()
        .render_pass(renderer.data.render_pass)
        .subpass(0)
        .framebuffer(renderer.data.framebuffers[image_index]);
    let begin = vk::CommandBufferBeginInfo::builder()
        .flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT
            | vk::CommandBufferUsageFlags::RENDER_PASS_CONTINUE)
        .inheritance_info(&inheritance);
    renderer.device.begin_command_buffer(command_buffer, &begin)?;
    renderer.device.cmd_bind_pipeline(command_buffer,
        vk::PipelineBindPoint::GRAPHICS, pipeline.pipeline);

    for (vertex_buffer, index_buffer, index_count, descriptor, constants) in draws {
        let descriptors = match camera_set {
            Some(camera) => vec![camera, descriptor],
            None => vec![descriptor],
        };
        renderer.device.cmd_bind_descriptor_sets(
            command_buffer,
            vk::PipelineBindPoint::GRAPHICS,
            pipeline.layout,
            0,
            &descriptors,
            &[]
        );
        renderer.device.cmd_bind_vertex_buffers(
            command_buffer,
            0,
            &[vertex_buffer],
            &[0]
        );
        renderer.device.cmd_bind_index_buffer(
            command_buffer,
            index_buffer,
            0,
            vk::IndexType::UINT32
        );
        let bytes = std::slice::from_raw_parts(
            &constants as *const TextPushConstants as *const u8,
            // Text3D shares the matrix/color prefix, without viewport or padding.
            if world_text { 80 } else { std::mem::size_of::<TextPushConstants>() },
        );
        renderer.device.cmd_push_constants(command_buffer, pipeline.layout,
            vk::ShaderStageFlags::VERTEX, 0, bytes);
        renderer.device.cmd_draw_indexed(command_buffer, index_count, 1, 0, 0, 0);
    }
    renderer.device.end_command_buffer(command_buffer)?;
    Ok(command_buffer)
}

unsafe fn update_skybox_command_buffer(
    renderer: &mut VulkanRenderer,
    image_index: usize,
    skybox: RenderSkybox,
) -> Result<vk::CommandBuffer> {
    ensure_secondary_command_buffer_images(
        &mut renderer.data.secondary_command_buffers, image_index,
    );

    let command_buffer = {
        let command_buffers = &mut renderer.data.secondary_command_buffers[image_index];

        while command_buffers.is_empty() {
            let allocate_info = vk::CommandBufferAllocateInfo::builder()
                .command_pool(renderer.data.command_pools[image_index])
                .level(vk::CommandBufferLevel::SECONDARY)
                .command_buffer_count(1);

            let command_buffer = renderer.device.allocate_command_buffers(&allocate_info)?[0];
            command_buffers.push(command_buffer);
        }

        command_buffers[0]
    };

    let pipeline = renderer.data.pipeline(PipelineKey::Skybox);
    let Some(mesh) = renderer
        .data
        .meshes
        .get(skybox.mesh.index)
        .and_then(|slot| slot.as_ref())
    else {
        return Ok(command_buffer);
    };

    let inheritance_info = vk::CommandBufferInheritanceInfo::builder()
        .render_pass(renderer.data.render_pass)
        .subpass(0)
        .framebuffer(renderer.data.framebuffers[image_index]);

    let info = vk::CommandBufferBeginInfo::builder()
        .flags(vk::CommandBufferUsageFlags::RENDER_PASS_CONTINUE)
        .inheritance_info(&inheritance_info);

    renderer
        .device
        .begin_command_buffer(command_buffer, &info)?;

    if mesh.vertex_layout != pipeline.vertex_layout {
        renderer.device.end_command_buffer(command_buffer)?;
        return Ok(command_buffer);
    }

    renderer.device.cmd_bind_pipeline(
        command_buffer,
        vk::PipelineBindPoint::GRAPHICS,
        pipeline.pipeline,
    );
    renderer
        .device
        .cmd_bind_vertex_buffers(command_buffer, 0, &[mesh.vertex_buffer], &[0]);
    renderer.device.cmd_bind_index_buffer(
        command_buffer,
        mesh.index_buffer,
        0,
        vk::IndexType::UINT32,
    );

    let global_set = renderer.data.global_descriptor_sets[image_index];
    let skybox_set = renderer.data.skybox_descriptor_sets[image_index];
    let sets = [global_set, skybox_set];

    renderer.device.cmd_bind_descriptor_sets(
        command_buffer,
        vk::PipelineBindPoint::GRAPHICS,
        pipeline.layout,
        0,
        &sets,
        &[],
    );

    renderer
        .device
        .cmd_draw_indexed(command_buffer, mesh.index_count, 1, 0, 0, 0);

    renderer.device.end_command_buffer(command_buffer)?;

    Ok(command_buffer)
}

// sort in o
fn sorted_render_indices(data: &VulkanData) -> Vec<usize> {
    let mut opaque_indices = Vec::new();
    let mut transparent_indices = Vec::new();
    let mut ui_indices = Vec::new();

    for (index, object) in data.render_objects.iter().enumerate() {
        if !object.is_visible {
            continue;
        }
        if data
            .meshes
            .get(object.mesh_index.index)
            .is_none_or(|slot| slot.is_none())
        {
            continue;
        }

        match object.material.pipeline_key {
            PipelineKey::Skybox => continue,
            PipelineKey::Transparent3D => transparent_indices.push(index),
            PipelineKey::Pbr3D | PipelineKey::SkinnedPbr3D
                if object.material.alpha_mode == super::types::RenderAlphaMode::Blend =>
            {
                transparent_indices.push(index);
            }
            PipelineKey::Ui2D => ui_indices.push(index),
            _ => opaque_indices.push(index),
        }
    }

    // order near is faster
    let camera_position = data.camera.position;
    transparent_indices.sort_by(|&a, &b| {
        let distance_a =
            distance_squared(data.render_objects[a].matrix.w.truncate(), camera_position);
        let distance_b =
            distance_squared(data.render_objects[b].matrix.w.truncate(), camera_position);

        distance_b
            .partial_cmp(&distance_a)
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    // Draw lower orders first; preserve the existing order for equal values.
    ui_indices.sort_by_key(|&index| data.render_objects[index].draw_order);

    let mut sorted_indices = opaque_indices;
    sorted_indices.extend(transparent_indices);
    sorted_indices.extend(ui_indices);
    sorted_indices
}

fn distance_squared(a: cgmath::Vector3<f32>, b: cgmath::Vector3<f32>) -> f32 {
    let d = a - b;
    d.x * d.x + d.y * d.y + d.z * d.z
}

unsafe fn update_secondary_command_buffer(
    renderer: &mut VulkanRenderer,
    image_index: usize,
    model_index: usize,
) -> Result<vk::CommandBuffer> {
    ensure_secondary_command_buffer_images(
        &mut renderer.data.secondary_command_buffers, image_index,
    );

    let command_buffer = {
        let command_buffers = &mut renderer.data.secondary_command_buffers[image_index];

        let command_slot = model_index + 1;

        while command_slot >= command_buffers.len() {
            let allocate_info = vk::CommandBufferAllocateInfo::builder()
                .command_pool(renderer.data.command_pools[image_index])
                .level(vk::CommandBufferLevel::SECONDARY)
                .command_buffer_count(1);

            let command_buffer = renderer.device.allocate_command_buffers(&allocate_info)?[0];
            command_buffers.push(command_buffer);
        }

        command_buffers[command_slot]
    };

    //  Model
    let object = &renderer.data.render_objects[model_index];
    if object.material.pipeline_key == PipelineKey::Skybox {
        return Ok(command_buffer);
    }

    let pipeline = if matches!(object.material.pipeline_key, PipelineKey::Pbr3D | PipelineKey::SkinnedPbr3D) {
        let transparent = object.material.alpha_mode == super::types::RenderAlphaMode::Blend;
        renderer.data.pipelines.iter()
            .find(|pipeline| pipeline.key == object.material.pipeline_key
                && pipeline.transparent == transparent)
            .ok_or_else(|| anyhow!("PBR pipeline not found (transparent={transparent})"))?
    } else {
        renderer.data.pipeline(object.material.pipeline_key)
    };
    let Some(mesh) = renderer
        .data
        .meshes
        .get(object.mesh_index.index)
        .and_then(|slot| slot.as_ref())
    else {
        return Ok(command_buffer);
    };

    let model = object.matrix;

    let model_bytes =
        std::slice::from_raw_parts(&model as *const Mat4 as *const u8, size_of::<Mat4>());

    let material = FragmentPushConstants {
        material_color: [
            object.material.base_color.x,
            object.material.base_color.y,
            object.material.base_color.z,
            object.material.base_color.w,
        ],
        material_flags: [if object.material.base_color_texture.is_some() { 1.0 } else { 0.0 }, 0.0, 0.0, 0.0],
    };

    let material_bytes = std::slice::from_raw_parts(
        &material as *const FragmentPushConstants as *const u8,
        std::mem::size_of::<FragmentPushConstants>(),
    );

    // Unique Info for Secondary Command buffeer
    let inheritance_info = vk::CommandBufferInheritanceInfo::builder()
        .render_pass(renderer.data.render_pass)
        .subpass(0)
        .framebuffer(renderer.data.framebuffers[image_index]);

    let info = vk::CommandBufferBeginInfo::builder()
        .flags(vk::CommandBufferUsageFlags::RENDER_PASS_CONTINUE)
        .inheritance_info(&inheritance_info);

    // Start command buffer
    renderer
        .device
        .begin_command_buffer(command_buffer, &info)?;

    debug_assert_eq!(mesh.vertex_layout, pipeline.vertex_layout);

    if mesh.vertex_layout != pipeline.vertex_layout {
        renderer.device.end_command_buffer(command_buffer)?;
        return Ok(command_buffer);
    }

    renderer.device.cmd_bind_pipeline(
        command_buffer,
        vk::PipelineBindPoint::GRAPHICS,
        pipeline.pipeline,
    );
    renderer
        .device
        .cmd_bind_vertex_buffers(command_buffer, 0, &[mesh.vertex_buffer], &[0]);
    renderer.device.cmd_bind_index_buffer(
        command_buffer,
        mesh.index_buffer,
        0,
        vk::IndexType::UINT32,
    );

    match pipeline.key {
        PipelineKey::Mesh3D => {
            let global_set = renderer.data.global_descriptor_sets[image_index];
            let texture_index = object.material.base_color_texture.map_or(0, |texture| texture.0);
            let material_set = renderer.data.material_descriptor_sets.get(texture_index)
                .and_then(Option::as_ref)
                .ok_or_else(|| anyhow!("Missing material descriptor for texture: {texture_index}"))?.set;
            let sets = [global_set, material_set];

            renderer.device.cmd_bind_descriptor_sets(
                command_buffer,
                vk::PipelineBindPoint::GRAPHICS,
                pipeline.layout,
                0,
                &sets,
                &[],
            );

            renderer.device.cmd_push_constants(
                command_buffer,
                pipeline.layout,
                vk::ShaderStageFlags::VERTEX,
                0,
                model_bytes,
            );
            renderer.device.cmd_push_constants(
                command_buffer,
                pipeline.layout,
                vk::ShaderStageFlags::FRAGMENT,
                64,
                material_bytes,
            );
        }
        PipelineKey::DebugLine3D => {
            let global_set = renderer.data.global_descriptor_sets[image_index];
            let sets = [global_set];

            renderer.device.cmd_bind_descriptor_sets(
                command_buffer,
                vk::PipelineBindPoint::GRAPHICS,
                pipeline.layout,
                0,
                &sets,
                &[],
            );

            renderer.device.cmd_push_constants(
                command_buffer,
                pipeline.layout,
                vk::ShaderStageFlags::VERTEX,
                0,
                model_bytes,
            );
        }
        PipelineKey::Transparent3D => {
            let global_set = renderer.data.global_descriptor_sets[image_index];
            let texture_index = object.material.base_color_texture.map_or(0, |texture| texture.0);
            let material_set = renderer.data.material_descriptor_sets.get(texture_index)
                .and_then(Option::as_ref)
                .ok_or_else(|| anyhow!("Missing material descriptor for texture: {texture_index}"))?.set;
            let sets = [global_set, material_set];

            renderer.device.cmd_bind_descriptor_sets(
                command_buffer,
                vk::PipelineBindPoint::GRAPHICS,
                pipeline.layout,
                0,
                &sets,
                &[],
            );

            renderer.device.cmd_push_constants(
                command_buffer,
                pipeline.layout,
                vk::ShaderStageFlags::VERTEX,
                0,
                model_bytes,
            );
            renderer.device.cmd_push_constants(
                command_buffer,
                pipeline.layout,
                vk::ShaderStageFlags::FRAGMENT,
                64,
                material_bytes,
            );
        }
        PipelineKey::Lit3D => {
            let global_set = renderer.data.global_descriptor_sets[image_index];
            let texture_index = object.material.base_color_texture.map_or(0, |texture| texture.0);
            let material_set = renderer.data.material_descriptor_sets.get(texture_index)
                .and_then(Option::as_ref)
                .ok_or_else(|| anyhow!("Missing material descriptor for texture: {texture_index}"))?.set;
            let light_set = renderer.data.light_descriptor_sets[image_index];

            let sets = [global_set, material_set, light_set];

            renderer.device.cmd_bind_descriptor_sets(
                command_buffer,
                vk::PipelineBindPoint::GRAPHICS,
                pipeline.layout,
                0,
                &sets,
                &[],
            );

            renderer.device.cmd_push_constants(
                command_buffer,
                pipeline.layout,
                vk::ShaderStageFlags::VERTEX,
                0,
                model_bytes,
            );
            renderer.device.cmd_push_constants(
                command_buffer,
                pipeline.layout,
                vk::ShaderStageFlags::FRAGMENT,
                64,
                material_bytes,
            );
        }
        PipelineKey::Ui2D => {
            let texture_index = object.material.base_color_texture.map_or(0, |texture| texture.0);
            let material_set = renderer.data.material_descriptor_sets.get(texture_index)
                .and_then(Option::as_ref)
                .ok_or_else(|| anyhow!("Missing material descriptor for texture: {texture_index}"))?.set;
            let sets = [material_set];

            renderer.device.cmd_bind_descriptor_sets(
                command_buffer,
                vk::PipelineBindPoint::GRAPHICS,
                pipeline.layout,
                0,
                &sets,
                &[],
            );

            renderer.device.cmd_push_constants(
                command_buffer,
                pipeline.layout,
                vk::ShaderStageFlags::VERTEX,
                0,
                model_bytes,
            );

            renderer.device.cmd_push_constants(
                command_buffer,
                pipeline.layout,
                vk::ShaderStageFlags::FRAGMENT,
                64,
                material_bytes,
            );
        }
        PipelineKey::Pbr3D | PipelineKey::SkinnedPbr3D => {
            let skinned = pipeline.key == PipelineKey::SkinnedPbr3D;
            let pbr_global_set = renderer.data.pbr_global_descriptor_sets[image_index];
            let material_set = renderer.data.pbr_material_descriptor_sets
                .get(&object.material.pbr_texture_key())
                .ok_or_else(|| anyhow!("Missing PBR material descriptor"))?.set;
            let light_set = renderer.data.light_descriptor_sets[image_index];

            let sets = [pbr_global_set, material_set, light_set];

            renderer.device.cmd_bind_descriptor_sets(
                command_buffer,
                vk::PipelineBindPoint::GRAPHICS,
                pipeline.layout,
                0,
                &sets,
                &[],
            );

            if skinned {
                renderer.device.cmd_bind_descriptor_sets(
                    command_buffer,
                    vk::PipelineBindPoint::GRAPHICS,
                    pipeline.layout,
                    3,
                    &[renderer.data.skinning_descriptor_sets[renderer.frame]],
                    &[],
                );
            }

            let (morph_set, morph_offset) = if mesh.morph.is_some() {
                let index = object.mesh_index.index * super::MAX_FRAMES_IN_FLIGHT + renderer.frame;
                let descriptor = renderer.data.morph_descriptor_sets.get(index).and_then(Option::as_ref)
                    .ok_or_else(|| anyhow!("Missing morph descriptor"))?;
                let frame = renderer.morph_weight_buffers.get(renderer.frame)
                    .ok_or_else(|| anyhow!("Missing morph weight buffer"))?;
                let range = frame.ranges.get(model_index).and_then(Option::as_ref)
                    .ok_or_else(|| anyhow!("Missing morph weight range"))?;
                (descriptor.set, range.offset)
            } else {
                let descriptor = renderer.data.morph_dummy_descriptor.as_ref()
                    .ok_or_else(|| anyhow!("Missing zero-morph descriptor"))?;
                (descriptor.set, 0)
            };
            renderer.device.cmd_bind_descriptor_sets(
                command_buffer,
                vk::PipelineBindPoint::GRAPHICS,
                pipeline.layout,
                if skinned { 4 } else { 3 },
                &[morph_set],
                &[morph_offset],
            );

            // The skinned pipeline shares its push constant range between both stages.
            let vertex_stages = if skinned {
                vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT
            } else {
                vk::ShaderStageFlags::VERTEX
            };
            let fragment_stages = if skinned {
                vertex_stages
            } else {
                vk::ShaderStageFlags::FRAGMENT
            };
            renderer.device.cmd_push_constants(
                command_buffer,
                pipeline.layout,
                vertex_stages,
                0,
                model_bytes,
            );

            let mut pbr_material = PbrMaterialPushConstants::from(&object.material);
            if skinned {
                let range = object.skin_index
                    .and_then(|index| renderer.skinning_buffers.get(renderer.frame)?.ranges.get(index))
                    .ok_or_else(|| anyhow!("Missing skinning range for skinned mesh"))?;
                // Preserve uint bits in the final eight bytes (shader offsets 120 and 124).
                pbr_material.normal_params[2] = f32::from_bits(range.offset);
                pbr_material.normal_params[3] = f32::from_bits(range.count);
            }
            let pbr_material_bytes = std::slice::from_raw_parts(
                &pbr_material as *const PbrMaterialPushConstants as *const u8,
                size_of::<PbrMaterialPushConstants>(),
            );
            renderer.device.cmd_push_constants(
                command_buffer,
                pipeline.layout,
                fragment_stages,
                64,
                pbr_material_bytes,
            );
        },
        PipelineKey::TextUi2D | PipelineKey::Text3D =>{
            renderer.device.end_command_buffer(command_buffer)?;
            return Ok(command_buffer);
        }
        PipelineKey::Skybox => {
            renderer.device.end_command_buffer(command_buffer)?;
            return Ok(command_buffer);
        }
    }

    renderer
        .device
        .cmd_draw_indexed(command_buffer, mesh.index_count, 1, 0, 0, 0);

    renderer.device.end_command_buffer(command_buffer)?;

    Ok(command_buffer)
}


#[cfg(test)]
mod text_tests {
    use super::*;

    #[test]
    fn ui_matrix_preserves_yz_position_scale_and_vertical_flip() {
        let transform = kani_volcano_math::Transform {
            position: vec3(9.0, 0.25, -0.5),
            scale: vec3(7.0, 2.0, -3.0),
            ..Default::default()
        };
        for (x, y) in [(-0.5, -0.5), (0.5, 0.5), (0.0, 0.0)] {
            let world = transform.matrix() * cgmath::Vector4::new(0.0, x, y, 1.0);
            assert_eq!(world.y, x * transform.scale.y + transform.position.y);
            assert_eq!(-world.z, -(y * transform.scale.z + transform.position.z));
        }
    }

    #[test]
    fn ui_matrix_applies_parent_rotation_in_yz_plane() {
        let parent = kani_volcano_math::Transform {
            rotation: vec3(90.0, 0.0, 0.0), ..Default::default()
        };
        let child = kani_volcano_math::Transform {
            position: vec3(0.0, 2.0, 0.0), ..Default::default()
        };
        let world = parent.matrix() * child.matrix() * cgmath::Vector4::new(0.0, 1.0, 0.0, 1.0);
        assert!(world.y.abs() < 1.0e-5);
        assert!((-world.z + 3.0).abs() < 1.0e-5);
        assert_eq!(std::mem::size_of::<Mat4>(), 64);
    }

    #[test]
    fn secondary_buffers_survive_repeated_image_index_changes() {
        let mut buffers = Vec::new();
        ensure_secondary_command_buffer_images(&mut buffers, 2);
        for (index, image_buffers) in buffers.iter_mut().enumerate() {
            image_buffers.resize(index + 1, vk::CommandBuffer::null());
        }
        let expected = buffers.clone();
        for image_index in [0, 1, 2, 0, 2, 1] {
            ensure_secondary_command_buffer_images(&mut buffers, image_index);
            assert_eq!(buffers, expected);
        }
        ensure_secondary_command_buffer_images(&mut buffers, 3);
        assert_eq!(&buffers[..3], expected.as_slice());
        assert!(buffers[3].is_empty());
    }

    #[test]
    fn push_constants_match_text_shader_offsets() {
        assert_eq!(std::mem::size_of::<TextPushConstants>(), 96);
        assert_eq!(std::mem::offset_of!(TextPushConstants, transform), 0);
        assert_eq!(std::mem::offset_of!(TextPushConstants, color), 64);
        assert_eq!(std::mem::offset_of!(TextPushConstants, viewport_size), 80);
        assert_eq!(std::mem::offset_of!(TextPushConstants, padding), 88);
    }

    #[test]
    fn push_constants_preserve_transform_and_combine_opacity() {
        let item = super::super::types::TextRenderItem {
            pipeline_key: PipelineKey::TextUi2D,
            mesh: super::super::types::MeshHandle::new(0, VertexLayout::Ui2D),
            atlas_page: 0,
            transform: kani_volcano_math::Transform {
                position: vec3(20.0, 30.0, 0.0),
                rotation: vec3(0.0, 0.0, 45.0),
                scale: vec3(2.0, 3.0, 1.0),
            },
            alpha: 0.5,
            color: [1.0, 0.25, 0.75, 0.5],
        };
        let constants = TextPushConstants::new(&item, vk::Extent2D { width: 1280, height: 720 });
        let expected: [[f32; 4]; 4] = item.transform.matrix().into();
        assert_eq!(constants.transform, expected);
        assert_eq!(constants.color, [1.0, 0.25, 0.75, 0.25]);
        assert_eq!(constants.viewport_size, [1280.0, 720.0]);
        assert_eq!(constants.padding, [0.0; 2]);
    }
}
