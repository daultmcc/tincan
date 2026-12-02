//! Platforms without an audio backend yet (such as macOS, until it has one: DESIGN.md,
//! Porting to macOS). Starting fails, and TinCan runs without audio, so the rest of the
//! application can still be built and used.

use crate::engine::Engine;
use crate::{Config, Event};

pub(crate) struct Platform;

impl Platform {
    pub fn start(_config: Config, _engine: Engine, _events: impl Fn(Event) + Send + 'static) -> Result<Platform, String> {
        Err("TinCan has no audio backend for this platform yet".into())
    }

    pub fn set_output(&self, _device: Option<String>) {}

    pub fn set_move_streams(&self, _move_streams: bool) {}

    pub fn shutdown(self) {}
}
