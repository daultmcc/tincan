//! The platform-neutral realtime half of a backend: it takes the newest [`EqParams`] from the
//! UI without locking, follows the sample rate, runs the [`Processor`] and flags clipping. A
//! platform backend only moves buffers in and out of [`Engine::process`].

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use tincan_core::dsp::{EqParams, Processor};

/// The rate the processor starts at, until the backend reports one.
const INITIAL_RATE: f64 = 48_000.0;

/// The UI side: hands parameters to the [`Engine`] and collects its clip flag.
pub(crate) struct EngineHandle {
    params: triple_buffer::Input<EqParams>,
    clipped: Arc<AtomicBool>,
}

/// The realtime side, owned by the platform's audio callback. Never allocates or locks.
pub struct Engine {
    params: triple_buffer::Output<EqParams>,
    processor: Processor,
    clipped: Arc<AtomicBool>,
}

pub(crate) fn new(params: &EqParams) -> (EngineHandle, Engine) {
    let (input, output) = triple_buffer::triple_buffer(params);
    let clipped = Arc::new(AtomicBool::new(false));
    let handle = EngineHandle { params: input, clipped: clipped.clone() };
    (handle, Engine { params: output, processor: Processor::new(INITIAL_RATE), clipped })
}

impl EngineHandle {
    pub fn set_params(&mut self, params: &EqParams) {
        self.params.write(*params);
    }

    pub fn take_clipped(&self) -> bool {
        self.clipped.swap(false, Ordering::Relaxed)
    }
}

impl Engine {
    /// Apply the EQ in place to one block of non-interleaved stereo audio at `sample_rate`
    /// (0 if not yet known, which keeps the current rate). `left` and `right` must be the same
    /// length.
    pub fn process(&mut self, sample_rate: u32, left: &mut [f32], right: &mut [f32]) {
        if sample_rate != 0 && sample_rate as f64 != self.processor.sample_rate() {
            self.processor.set_sample_rate(sample_rate as f64);
        }
        let peak = self.processor.process(self.params.read(), left, right);
        if peak > 1.0 {
            self.clipped.store(true, Ordering::Relaxed);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn follows_params_rate_and_reports_clipping() {
        let (mut handle, mut engine) = new(&EqParams::default());
        let (mut l, mut r) = (vec![0.5f32; 256], vec![0.5f32; 256]);
        engine.process(44_100, &mut l, &mut r);
        assert_eq!(engine.processor.sample_rate(), 44_100.0);
        assert!(!handle.take_clipped());
        handle.set_params(&EqParams { preamp_db: 12.0, ..EqParams::default() });
        for _ in 0..100 {
            let (mut l, mut r) = (vec![0.5f32; 256], vec![0.5f32; 256]);
            engine.process(0, &mut l, &mut r);
        }
        assert_eq!(engine.processor.sample_rate(), 44_100.0);
        assert!(handle.take_clipped());
        assert!(!handle.take_clipped());
    }
}
