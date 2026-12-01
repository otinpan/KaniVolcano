use kani_volcano_engine::TransformComponent;
use kani_volcano_engine::*;
use anyhow::{Result};
use crate::{MoveComponent};


#[derive(Clone, Debug)]
pub struct MoveSystem;

impl UpdateSystem for MoveSystem{
    fn update(&mut self, context: &mut UpdateContext<'_>) -> Result<()>{
        let delta_time=context.delta_seconds();

        for (_,transform_c,move_c) in context.query2_mut_mut::<TransformComponent,MoveComponent>(){
            let delta=move_c.velocity*delta_time;
            transform_c.transform.translate(delta);
        }
        Ok(())
    }
}
