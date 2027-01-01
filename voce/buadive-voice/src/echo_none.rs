//! Only macOS takes its own sound out of the microphone for us. Elsewhere the microphone is used as it is:
//! what comes back from the speakers is recognized by its words, in `capture` and `speech_out`.
use anyhow::{Result, bail};
use std::sync::mpsc;

/// There is never one.
pub(crate) enum QuietMic {}

pub(crate) struct Listening<'a>(&'a mut QuietMic);

impl QuietMic {
    pub(crate) fn new(_microphone: &str) -> Result<Self> {
        bail!("only macOS does this")
    }

    pub(crate) fn fits(&self, _microphone: &str) -> bool {
        match *self {}
    }

    pub(crate) fn listen(&mut self) -> Result<Listening<'_>> {
        Ok(Listening(self))
    }
}

impl Listening<'_> {
    pub(crate) fn audio(&self) -> &mpsc::Receiver<Vec<f32>> {
        match *self.0 {}
    }

    pub(crate) fn output_unchanged(&self) -> bool {
        match *self.0 {}
    }
}

/// So that nobody tries to set one up.
pub(crate) fn microphone_allowed() -> bool {
    false
}
