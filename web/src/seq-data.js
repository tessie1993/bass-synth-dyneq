// ARP / CLIP parameter ids and option names. Banks, factory patterns, note packing and MIDI files live in the Rust engine.

import { rustIds, rustLabels } from './web-audio.js';

// Named ids (crates/dsp/src/param_ids.rs), filled from the Rust engine tables before any UI mounts
export const SEQ_ID = rustIds('SEQ_ID');

// Option labels (crates/dsp/src/labels.rs), filled from the Rust engine tables before any UI mounts
export const SEQ_SHAPE_NAMES = rustLabels('SEQ_SHAPE');
export const SEQ_RANGE_SHAPE_NAMES = rustLabels('SEQ_RANGE_SHAPE');
export const SEQ_RATE_NAMES = rustLabels('SEQ_RATE');
export const SEQ_QUANT_NAMES = rustLabels('SEQ_QUANT');
export const SEQ_CLIP_MODE_NAMES = rustLabels('SEQ_CLIP_MODE');
export const SEQ_CLIP_TIME_NAMES = rustLabels('SEQ_CLIP_TIME');
export const SEQ_CLIP_RATE_NAMES = rustLabels('SEQ_CLIP_RATE');
export const SEQ_CLIP_FEEL_NAMES = rustLabels('SEQ_CLIP_FEEL');
export const SEQ_KB_SPAN_NAMES = rustLabels('SEQ_KB_SPAN');
