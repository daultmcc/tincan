//! Audio backends (DESIGN.md, Audio routing; Platform).
//!
//! [`Backend`] is the same on every platform. The platform-neutral half, the [`engine`] that
//! applies the EQ in the realtime callback, is shared; each platform module supplies the
//! other half (the virtual device, routing, devices and buffer I/O) as a `Platform` type with
//! `start`, `set_output`, `set_move_streams` and `shutdown`, and is selected at compile time.

mod engine;

#[cfg(target_os = "linux")]
mod pipewire;
#[cfg(target_os = "linux")]
use pipewire as platform;

#[cfg(not(target_os = "linux"))]
mod unsupported;
#[cfg(not(target_os = "linux"))]
use unsupported as platform;

pub use engine::Engine;
use tincan_core::dsp::EqParams;

/// An output device.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Device {
    /// Stable identifier, saved in the state file: the PipeWire node name on Linux.
    pub id: String,
    pub description: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// The output devices available (every one except TinCan's own).
    Devices(Vec<Device>),
    /// The id of the device TinCan is outputting to, and whether it is the selected one
    /// (rather than a fallback because the selected one is missing).
    Output { device: Option<String>, is_selected: bool },
    SampleRate(u32),
    Error(String),
}

#[derive(Clone, Debug)]
pub struct Config {
    /// Route system audio through TinCan (on Linux: make it the default sink).
    pub route: bool,
    /// Also move streams onto TinCan, including ones pinned to another device (only with `route`).
    pub move_streams: bool,
    /// Id of the selected output device; `None` uses the system default at startup.
    pub output: Option<String>,
}

/// Handle to the running backend. Dropping it shuts the backend down, restoring routing.
pub struct Backend {
    engine: engine::EngineHandle,
    platform: platform::Platform,
}

impl Backend {
    /// Start the backend. `events` is called on a backend thread.
    pub fn start(
        config: Config,
        params: &EqParams,
        events: impl Fn(Event) + Send + 'static,
    ) -> Result<Backend, String> {
        let (handle, engine) = engine::new(params);
        let platform = platform::Platform::start(config, engine, events)?;
        Ok(Backend { engine: handle, platform })
    }

    pub fn set_params(&mut self, params: &EqParams) {
        self.engine.set_params(params);
    }

    /// Whether the output went above full scale since the last call.
    pub fn take_clipped(&self) -> bool {
        self.engine.take_clipped()
    }

    pub fn set_output(&self, device: Option<String>) {
        self.platform.set_output(device);
    }

    /// Start or stop moving streams onto TinCan. Stopping returns the streams TinCan moved.
    pub fn set_move_streams(&self, move_streams: bool) {
        self.platform.set_move_streams(move_streams);
    }

    /// Restore routing and stop.
    pub fn shutdown(self) {
        self.platform.shutdown();
    }
}
