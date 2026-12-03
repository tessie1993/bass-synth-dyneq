//! SAMPLER instrument: one sample played in CLASSIC, ONE-SHOT or SLICE mode.

use super::clips::{Note, WarpMode};
use super::pool::SamplePool;

pub const MAX_VOICES: usize = 32;
pub const MAX_SLICES: usize = 128;
pub const MAX_TRANSIENT_SLICES: usize = 64;
pub const SLICE_BASE_NOTE: u8 = 36;

pub mod field {
    pub const MODE: u32 = 0;
}

pub const NUM_FIELDS: usize = 80;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct KitSlice {
    pub note: u8,
    pub sample: i32,
    pub start: f32,
    pub end: f32,
    pub reverse: bool,
}

pub struct InstSampler {
    pub sample: i32,
}

impl InstSampler {
    pub fn new(sr: f32) -> Self {
        todo!()
    }
    pub fn set_sample_rate(&mut self, sr: f32) {
        todo!()
    }
    pub fn set_sample(&mut self, id: i32, pool: &SamplePool) {
        todo!()
    }
    pub fn set(&mut self, field: u32, v: f32) -> bool {
        todo!()
    }
    pub fn get(&self, field: u32) -> f32 {
        todo!()
    }
    pub fn note_on(&mut self, note: u8, vel: f32, pool: &SamplePool, bpm: f32) {
        todo!()
    }
    pub fn note_off(&mut self, note: u8) {
        todo!()
    }
    pub fn all_off(&mut self) {
        todo!()
    }
    pub fn panic(&mut self) {
        todo!()
    }
    pub fn render(&mut self, pool: &SamplePool, bpm: f32) -> (f32, f32) {
        todo!()
    }
    pub fn is_idle(&self) -> bool {
        todo!()
    }
    pub fn active_voices(&self) -> usize {
        todo!()
    }
    pub fn voice_positions(&self, out: &mut [f32]) -> usize {
        todo!()
    }
    pub fn slices(&self) -> &[f64] {
        todo!()
    }
    pub fn set_slices(&mut self, frames: &[f32]) -> usize {
        todo!()
    }
    pub fn add_slice(&mut self, frame: f64) -> i32 {
        todo!()
    }
    pub fn move_slice(&mut self, i: usize, frame: f64) -> bool {
        todo!()
    }
    pub fn remove_slice(&mut self, i: usize) -> bool {
        todo!()
    }
    pub fn needs_analysis(&self) -> bool {
        todo!()
    }
    pub fn analyse(&mut self, pool: &SamplePool, bpm: f32) -> usize {
        todo!()
    }
    pub fn slices_to_kit(&self, pool: &SamplePool) -> Vec<KitSlice> {
        todo!()
    }
    pub fn slices_to_midi(&self, pool: &SamplePool, bpm: f32) -> (Vec<Note>, f64) {
        todo!()
    }
    pub fn warp_as_beats(&mut self, beats: f64, pool: &SamplePool) {
        todo!()
    }
    pub fn warp_scale(&mut self, k: f64) {
        todo!()
    }
    pub fn write(&self, out: &mut Vec<u8>) {
        todo!()
    }
    pub fn read(&mut self, data: &[u8], at: &mut usize) -> bool {
        todo!()
    }
}
