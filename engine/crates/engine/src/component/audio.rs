use super::Component;
use anyhow::{Result};
use crate::{AudioAssetId, AudioEmitterId};
use kani_volcano_audio::{PlaybackSettings};

pub struct AudioSourceComponent{
    pub audio: AudioAssetId,
    pub emitter: Option<AudioEmitterId>,
    pub settings: PlaybackSettings,
}

impl AudioSourceComponent{
    pub fn new(
        audio: AudioAssetId,
        emitter: Option<AudioEmitterId>,
        settings: PlaybackSettings,
    ) ->Result<Self>{
        Ok(Self { audio, emitter, settings })
    }

}

impl Component for AudioSourceComponent {}