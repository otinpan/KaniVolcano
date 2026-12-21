use anyhow::Result;
use cgmath::{Vector3, vec3};
use kani_volcano_engine::prelude::*;

// Transform applies Z before X. Rotate local +X toward the requested direction.
pub fn aim(d: Vector3<f32>) -> Vector3<f32> {
    vec3(
        d.z.atan2(d.y).to_degrees(),
        0.0,
        d.y.hypot(d.z).atan2(d.x).to_degrees(),
    )
}

pub fn fixed_lights(context: &mut SceneContext<'_>) -> Result<()> {
    context.spawn_ambient_light(AmbientLightComponent::default())?;
    context.spawn_directional_light(
        aim(vec3(-0.8, -1.0, -1.0)),
        DirectionalLightComponent::default(),
    )?;
    for (position, color, intensity, range) in [
        (vec3(-5.0, 0.0, 2.5), vec3(1.0, 0.85, 0.65), 2.0, 6.0),
        (vec3(-5.0, 2.0, 1.5), vec3(0.35, 0.55, 1.0), 1.5, 5.0),
        (vec3(-5.0, -2.0, 1.5), vec3(1.0, 0.35, 0.45), 1.5, 5.0),
    ] {
        context.spawn_point_light(
            position,
            PointLightComponent {
                color,
                intensity,
                range,
            },
        )?;
    }
    Ok(())
}

pub fn camera_lights(context: &mut SceneContext<'_>) -> Result<()> {
    fixed_lights(context)?;
    let (camera, view, transform) = context
        .query2::<CameraComponent, TransformComponent>()
        .next()
        .ok_or_else(|| anyhow::anyhow!("Camera light requires a camera"))?;
    let position = transform.transform.position;
    let rotation = aim(view.target - position);
    let light = context.spawn_spot_light(
        Transform {
            position,
            rotation,
            ..Default::default()
        },
        SpotLightComponent {
            color: vec3(1.0, 1.0, 0.85),
            intensity: 3.0,
            range: 12.0,
            inner_angle: 14.9,
            outer_angle: 15.1,
        },
    )?;
    context.add_update_system("camera_light", CameraLight { camera, light });
    Ok(())
}

struct CameraLight {
    camera: EntityId,
    light: EntityId,
}

impl UpdateSystem for CameraLight {
    fn update(&mut self, context: &mut UpdateContext<'_>) -> Result<()> {
        let Some(camera) = context.get_component::<CameraComponent>(self.camera) else {
            return Ok(());
        };
        let Some(t) = context.get_component::<TransformComponent>(self.camera) else {
            return Ok(());
        };
        let position = t.transform.position;
        let rotation = aim(camera.target - position);
        if let Some(light) = context.get_component_mut::<TransformComponent>(self.light) {
            light.transform.position = position;
            light.transform.rotation = rotation;
        }
        Ok(())
    }
}

#[test]
fn light_forward_matches_target() {
    use cgmath::InnerSpace;
    for d in [
        vec3(-1.0, 0.0, 0.0),
        vec3(-0.8, -1.0, -1.0),
        vec3(0.2, 0.3, 0.9),
    ] {
        let t = Transform {
            rotation: aim(d),
            ..Default::default()
        };
        assert!((t.matrix().x.truncate() - d.normalize()).magnitude() < 1e-5);
    }
}
