use super::Component;
use crate::AnimationAssetId;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnimationSource {
    /// Index in the glTF model's animation list.
    Model(usize),
    /// A clip registered independently of the model.
    Registered(AnimationAssetId),
}

#[derive(Clone, Debug, Default)]
pub struct AnimationPlayerComponent {
    pub(crate) playback: AnimationPlayback,
    pub(crate) transition: Option<AnimationTransition>,
}

#[derive(Clone, Debug)]
pub(crate) struct AnimationPlayback {
    pub(crate) source: AnimationSource,
    pub(crate) time: f32,
    pub(crate) speed: f32,
    pub(crate) looping: bool,
    pub(crate) playing: bool,
}

#[derive(Clone, Debug)]
pub(crate) struct AnimationTransition{
    pub(crate) from: AnimationPlayback,
    pub(crate) elapsed: f32,
    pub(crate) duration: f32,
}

impl Default for AnimationPlayback {
    fn default() -> Self{
        Self{
            source: AnimationSource::Model(0),
            time: 0.0,
            speed: 1.0,
            looping: true,
            playing: false,
        }
    }
}

impl AnimationPlayerComponent {
    pub fn source(&self) -> AnimationSource { self.playback.source }
    /// Current playback position in seconds.
    pub fn time(&self) -> f32 { self.playback.time }
    pub fn speed(&self) -> f32 { self.playback.speed }
    pub fn is_looping(&self) -> bool { self.playback.looping }
    pub fn is_playing(&self) -> bool { self.playback.playing }

    // animation blending
    pub fn is_transitioning(&self) -> bool { self.transition.is_some() }
    pub fn transition_progress(&self) -> Option<f32> {
        self.transition.as_ref().map(|transition| {
            (transition.elapsed / transition.duration).clamp(0.0, 1.0)
        })
    }
    pub fn previous_source(&self) -> Option<AnimationSource>{
        self.transition.as_ref().map(|transition|{
            transition.from.source
        })
    }

}


impl Component for AnimationPlayerComponent {}
