use super::Component;

#[derive(Clone, Debug, Default)]
pub struct AnimationPlayerComponent {
    pub(crate) playback: AnimationPlayback,
}

#[derive(Clone, Debug)]
pub(crate) struct AnimationPlayback {
    pub(crate) animation_index: usize,
    pub(crate) time: f32,
    pub(crate) speed: f32,
    pub(crate) looping: bool,
    pub(crate) playing: bool,
}

impl Default for AnimationPlayback {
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

impl AnimationPlayerComponent {
    pub fn animation_index(&self) -> usize { self.playback.animation_index }
    /// Current playback position in seconds.
    pub fn time(&self) -> f32 { self.playback.time }
    pub fn speed(&self) -> f32 { self.playback.speed }
    pub fn is_looping(&self) -> bool { self.playback.looping }
    pub fn is_playing(&self) -> bool { self.playback.playing }
}

impl Component for AnimationPlayerComponent {}
