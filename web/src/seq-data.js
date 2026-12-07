// ARP / CLIP parameter ids and option names. Banks, factory patterns, note packing and MIDI files live in the engine.

import { engineIds, engineLabels } from './params.js';

// Named ids (crates/dsp/src/param_ids.rs), filled from the engine tables before any UI mounts
export const SEQ_ID = engineIds('SEQ_ID');
export const SEQ_CLIP_NOTES = 60;
export const SEQ_SLOTS = 12;

// Option labels (crates/dsp/src/labels.rs), filled from the engine tables before any UI mounts
export const SEQ_SHAPE_NAMES = engineLabels('SEQ_SHAPE');
export const SEQ_RANGE_SHAPE_NAMES = engineLabels('SEQ_RANGE_SHAPE');
export const SEQ_RATE_NAMES = engineLabels('SEQ_RATE');
export const SEQ_QUANT_NAMES = engineLabels('SEQ_QUANT');
export const SEQ_CLIP_MODE_NAMES = engineLabels('SEQ_CLIP_MODE');
export const SEQ_CLIP_TIME_NAMES = engineLabels('SEQ_CLIP_TIME');
export const SEQ_CLIP_RATE_NAMES = engineLabels('SEQ_CLIP_RATE');
export const SEQ_CLIP_FEEL_NAMES = engineLabels('SEQ_CLIP_FEEL');
export const SEQ_KB_SPAN_NAMES = engineLabels('SEQ_KB_SPAN');
