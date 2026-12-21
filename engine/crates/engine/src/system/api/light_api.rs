use anyhow::{ensure, Result};
use cgmath::Vector3;
use kani_volcano_math::Transform;

use crate::{
    AmbientLightComponent, Component, DirectionalLightComponent, EntityApi, EntityId,
    PointLightComponent, SpotLightComponent, TransformComponent, VisibilityComponent,
};

pub trait LightApi: EntityApi {
    fn spawn_point_light(
        &mut self,
        position: Vector3<f32>,
        light: PointLightComponent,
    ) -> Result<EntityId> {
        ensure!(light.range.is_finite() && light.range > 0.0, "Invalid point light range");
        let transform = Transform { position, ..Default::default() };
        spawn_light(self, Some(transform), light)
    }

    /// Local +X is forward. Cone angles are half-angles in degrees.
    fn spawn_spot_light(
        &mut self,
        transform: Transform,
        light: SpotLightComponent,
    ) -> Result<EntityId> {
        ensure!(light.range.is_finite() && light.range > 0.0, "Invalid spot light range");
        ensure!(
            light.inner_angle >= 0.0 && light.inner_angle < light.outer_angle && light.outer_angle <= 180.0,
            "Spot light angles must satisfy 0 <= inner < outer <= 180 degrees"
        );
        spawn_light(self, Some(transform), light)
    }

    /// Rotates the local +X direction using Euler angles in degrees.
    fn spawn_directional_light(
        &mut self,
        rotation: Vector3<f32>,
        light: DirectionalLightComponent,
    ) -> Result<EntityId> {
        let transform = Transform { rotation, ..Default::default() };
        spawn_light(self, Some(transform), light)
    }

    fn spawn_ambient_light(&mut self, light: AmbientLightComponent) -> Result<EntityId> {
        spawn_light(self, None, light)
    }
}

fn spawn_light(
    api: &mut (impl EntityApi + ?Sized),
    transform: Option<Transform>,
    light: impl Component,
) -> Result<EntityId> {
    let entity = api.spawn();
    if let Some(transform) = transform {
        api.add_component(entity, TransformComponent { transform })?;
    }
    api.add_component(entity, VisibilityComponent::default())?;
    api.add_component(entity, light)?;
    Ok(entity)
}

impl LightApi for crate::SceneContext<'_> {}
impl LightApi for crate::UpdateContext<'_> {}
impl LightApi for crate::CommandContext<'_> {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Input, Resources, SceneContext, SceneId, Scheduler, Time, World};
    use cgmath::vec3;

    #[test]
    fn scene_lights_validate_before_spawn_and_follow_scene_lifetime() {
        let mut world = World::default();
        let mut resources = Resources::default();
        let mut scheduler = Scheduler::default();
        let input = Input::default();
        let time = Time::default();
        let mut ctx = SceneContext::new(SceneId(1), &mut world, &input, &time,
            &mut resources, &mut scheduler);
        let invalid = SpotLightComponent { outer_angle: 10.0, ..Default::default() };
        assert!(ctx.spawn_spot_light(Transform::default(), invalid).is_err());
        assert_eq!(ctx.entity_count(), 0);

        let position = vec3(1.0, 2.0, 3.0);
        let rotation = vec3(0.0, 90.0, 0.0);
        let point = ctx.spawn_point_light(position, Default::default()).unwrap();
        let spot = ctx.spawn_spot_light(Transform::default(), Default::default()).unwrap();
        let sun = ctx.spawn_directional_light(rotation, Default::default()).unwrap();
        let ambient = ctx.spawn_ambient_light(Default::default()).unwrap();
        assert_eq!(ctx.get_component::<TransformComponent>(point).unwrap().transform.position, position);
        assert_eq!(ctx.get_component::<TransformComponent>(sun).unwrap().transform.rotation, rotation);
        assert!(ctx.has_component::<SpotLightComponent>(spot));
        assert!(!ctx.has_component::<TransformComponent>(ambient));
        assert_eq!(ctx.query1::<VisibilityComponent>().filter(|(_, v)| v.is_visible).count(), 4);
        assert_eq!(ctx.despawn_scene_owned_entities(), 4);
    }
}
