use super::Component;

#[derive(Clone, Debug)]
pub struct AnimationPlayerComponent {
    pub animation_index: usize,
    pub time: f32,
    pub speed: f32,
    pub looping: bool,
    pub playing: bool,
}

impl Default for AnimationPlayerComponent {
    fn default() -> Self{
        Self{
            animation_index: 0,
            time: 0.0,
            speed: 1.0,
            looping: true,
            playing: false,
        }
    }
}

impl Component for AnimationPlayerComponent {}
