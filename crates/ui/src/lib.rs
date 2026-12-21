//! UI presentation, view projection, and navigation laws for Bass Synth + Dynamic EQ.
//!
//! Strictly separated from `bass-synth-dsp` (one-way dependency: `ui` -> `dsp`, never the reverse).
//! All view projection runs off the AudioWorklet thread against plain numeric parameter snapshots
//! and telemetry buffers.

#![forbid(unsafe_code)]

pub mod eq_view;
pub mod fx_view;
pub mod phone_nav;
pub mod view;
