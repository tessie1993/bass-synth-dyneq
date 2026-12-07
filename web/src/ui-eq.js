import {
  PARAM_ID,
  eqBandParam,
  eqHarmDynFundParam,
  eqModParam,
  EQ_FILTER_TYPE_NAMES,
  EQ_BAND_COLORS,
  EQ_ACTION,
  EQ_SOURCE_PROFILES,
  EQ_DETECTOR_MODES,
  EQ_TRANSFER_SHAPES,
  EQ_MOD_TYPES,
  EQ_MOD_TARGETS,
  EQ_BAND_CHANNELS,
  freqToNorm,
  normToFreq,
  freqToNoteName,
  createKnob,
  TELE,
  EQ_EDGE_SLOPES,
  EQ_BAND_SLOPES,
} from './params.js';
import { makeCollapsible } from './ui-shell.js';
import { SC_AUDIO_SOURCES, SC_EQ_SRC, SC_EQ_LISTEN, MOD_SOURCE_NAMES } from './params.js';

export function mountDynamicEqUi(container, engine, modHooks) {
  const markModDest = (modHooks && modHooks.markModDest) || ((e) => e);
  const registerModKnob = (modHooks && modHooks.registerModKnob) || ((id, k) => k);
  if (!container) {
    throw new Error('mountDynamicEqUi: container element is required');
  }

  // ---------------------------------------------------------------------------
  // 1. Idempotent Melda UraniumDark / Steel-Blue Style Injection
  // ---------------------------------------------------------------------------
  if (typeof document !== 'undefined' && !document.getElementById('melda-eq-styles')) {
    const styleEl = document.createElement('style');
    styleEl.id = 'melda-eq-styles';
    styleEl.textContent = `
      .meq-root {
        --meq-header: #171717;
        --meq-melda-red: #b83b39;
        --meq-knob-bar: #15262e;
        --meq-well: #132028;
        --meq-panel-hdr: #243c48;
        --meq-panel-bg: #182730;
        --meq-btn: #22333d;
        --meq-btn-hover: #2c4350;
        --meq-border: #2f4b59;
        --meq-green: #008e1c;
        --meq-green-dark: #13792f;
        --meq-sky: #7ab0cc;
        --meq-sky-dark: #367598;
        --meq-coral: #dfa1a2;
        --meq-crimson: #98373e;
        --meq-text: #dde8ee;
        --meq-muted: #8ea4b0;
        background: #141f26;
        color: var(--meq-text);
        font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, Inter, sans-serif;
        font-size: 11px;
        line-height: 1.25;
        border: 1px solid #2b3e49;
        border-radius: 6px;
        overflow: hidden;
        user-select: none;
        -webkit-user-select: none;
        box-sizing: border-box;
      }
      .meq-root *, .meq-root *::before, .meq-root *::after {
        box-sizing: border-box;
      }
      .meq-btn {
        background: var(--meq-btn);
        color: var(--meq-text);
        border: 1px solid var(--meq-border);
        border-radius: 3px;
        padding: 4px 8px;
        font-size: 11px;
        font-weight: 600;
        cursor: pointer;
        display: inline-flex;
        align-items: center;
        justify-content: center;
        gap: 5px;
        min-height: 26px;
        white-space: nowrap;
        transition: background 0.12s, border-color 0.12s, color 0.12s;
      }
      .meq-btn:hover { background: var(--meq-btn-hover); }
      .meq-btn.active-green {
        background: var(--meq-green);
        border-color: #20b83c;
        color: #ffffff;
      }
      .meq-btn.active-sky {
        background: var(--meq-sky);
        border-color: #a9d3e8;
        color: #0e1a21;
      }
      .meq-btn.active-red {
        background: var(--meq-melda-red);
        border-color: #e05c5a;
        color: #ffffff;
      }
      .meq-btn.active-amber {
        background: #b57b24;
        border-color: #e0a448;
        color: #ffffff;
      }
      .meq-btn.dimmed {
        opacity: 0.48;
      }
      .meq-select {
        background: var(--meq-well);
        color: var(--meq-text);
        border: 1px solid var(--meq-border);
        border-radius: 3px;
        padding: 3px 6px;
        font-size: 11px;
        font-weight: 600;
        min-height: 26px;
        cursor: pointer;
      }
      /* Row 1: Titlebar */
      .meq-titlebar {
        background: var(--meq-header);
        border-bottom: 1px solid #2b2b2b;
        padding: 6px 10px;
        display: flex;
        align-items: center;
        justify-content: space-between;
        flex-wrap: wrap;
        gap: 6px;
      }
      .meq-brand {
        display: flex;
        align-items: center;
        gap: 8px;
        flex-wrap: wrap;
      }
      .meq-logo-m {
        display: inline-flex;
        align-items: center;
        justify-content: center;
        width: 24px;
        height: 20px;
        background: var(--meq-melda-red);
        color: #fff;
        font-weight: 900;
        font-size: 13px;
        clip-path: polygon(8% 100%, 0% 15%, 24% 0%, 50% 62%, 76% 0%, 100% 15%, 92% 100%, 76% 100%, 72% 44%, 50% 90%, 28% 44%, 24% 100%);
        flex-shrink: 0;
      }
      .meq-title-txt {
        font-size: 13px;
        font-weight: 700;
        letter-spacing: 0.2px;
        color: #f0f4f7;
      }
      .meq-ver-tag {
        font-size: 10px;
        color: var(--meq-muted);
        font-weight: 600;
      }
      .meq-utils-group {
        display: flex;
        align-items: center;
        flex-wrap: wrap;
        gap: 4px;
      }
      .meq-slots {
        display: inline-flex;
        border: 1px solid var(--meq-border);
        border-radius: 3px;
        overflow: hidden;
      }
      .meq-slot-btn {
        background: var(--meq-btn);
        color: var(--meq-muted);
        border: none;
        border-right: 1px solid var(--meq-border);
        padding: 3px 6px;
        font-size: 10px;
        font-weight: 700;
        cursor: pointer;
        min-width: 22px;
        min-height: 24px;
      }
      .meq-slot-btn:last-child { border-right: none; }
      .meq-slot-btn.active {
        background: var(--meq-sky-dark);
        color: #fff;
      }
      /* Row 2: 6 Knobs + 2 Horizontal Bars */
      .meq-knob-strip {
        background: var(--meq-knob-bar);
        border-bottom: 1px solid var(--meq-border);
        padding: 6px 10px;
        display: grid;
        grid-template-columns: repeat(6, minmax(64px, 1fr));
        gap: 6px;
        align-items: center;
      }
      .meq-knob-slot {
        display: flex;
        justify-content: center;
        align-items: center;
      }
      .meq-bar-strip {
        background: #132129;
        border-bottom: 1px solid var(--meq-border);
        padding: 5px 10px;
        display: grid;
        grid-template-columns: 1fr 1fr;
        gap: 10px;
      }
      .meq-hbar {
        position: relative;
        height: 22px;
        background: var(--meq-well);
        border: 1px solid var(--meq-border);
        border-radius: 3px;
        overflow: hidden;
        cursor: ew-resize;
        touch-action: none;
        display: flex;
        align-items: center;
        justify-content: space-between;
        padding: 0 8px;
      }
      .meq-hbar-fill {
        position: absolute;
        left: 0;
        top: 0;
        bottom: 0;
        pointer-events: none;
        opacity: 0.78;
      }
      .meq-hbar-lbl, .meq-hbar-val {
        position: relative;
        z-index: 1;
        font-size: 11px;
        font-weight: 600;
        text-shadow: 0 1px 2px rgba(0,0,0,0.75);
      }
      /* Row 3: Graph Header Toolbar */
      .meq-graph-bar {
        background: #1b2d37;
        border-bottom: 1px solid var(--meq-border);
        padding: 5px 8px;
        display: flex;
        align-items: center;
        justify-content: space-between;
        flex-wrap: wrap;
        gap: 6px;
      }
      .meq-edge-grp {
        display: inline-flex;
        align-items: center;
        gap: 4px;
        background: var(--meq-well);
        border: 1px solid var(--meq-border);
        border-radius: 3px;
        padding: 2px 4px;
      }
      .meq-edge-freq {
        font-size: 11px;
        font-weight: 700;
        color: #dce9f0;
        min-width: 56px;
        text-align: center;
        cursor: ew-resize;
        touch-action: none;
        padding: 2px 4px;
      }
      .meq-graph-ctrls {
        display: flex;
        align-items: center;
        flex-wrap: wrap;
        gap: 4px;
        position: relative;
      }
      .meq-areas-wrap {
        position: relative;
        display: inline-flex;
      }
      .meq-areas-menu {
        position: absolute;
        top: calc(100% + 4px);
        left: 0;
        z-index: 60;
        width: 220px;
        max-height: 300px;
        overflow-y: auto;
        background: #172730;
        border: 1px solid var(--meq-sky-dark);
        border-radius: 4px;
        box-shadow: 0 10px 28px rgba(0,0,0,0.65);
        padding: 4px;
        display: none;
      }
      .meq-areas-menu.open { display: block; }
      .meq-area-item {
        display: flex;
        align-items: center;
        justify-content: space-between;
        width: 100%;
        text-align: left;
        background: transparent;
        border: none;
        color: var(--meq-text);
        padding: 5px 8px;
        font-size: 11px;
        border-radius: 3px;
        cursor: pointer;
      }
      .meq-area-item:hover { background: #263f4d; }
      .meq-area-item.active {
        background: var(--meq-green);
        color: #fff;
        font-weight: 700;
      }
      /* Row 4: EQ Canvas + Right Meters/Utilities */
      .meq-stage {
        display: grid;
        grid-template-columns: 1fr 164px;
        background: #142129;
        border-bottom: 1px solid var(--meq-border);
      }
      .meq-canvas-wrap {
        position: relative;
        min-height: 310px;
        height: 340px;
        background: #7f95a1;
        overflow: hidden;
      }
      .meq-canvas {
        display: block;
        width: 100%;
        height: 100%;
        touch-action: none;
        cursor: crosshair;
      }
      .meq-hud {
        position: absolute;
        top: 8px;
        left: 46px;
        pointer-events: none;
        background: rgba(18, 28, 36, 0.78);
        color: #e9f3f8;
        border: 1px solid rgba(122, 176, 204, 0.4);
        border-radius: 3px;
        padding: 3px 7px;
        font-size: 10px;
        font-weight: 600;
        font-variant-numeric: tabular-nums;
      }
      /* Right Side Meters + Mod 1-4 */
      .meq-side-panel {
        background: #15252e;
        border-left: 1px solid var(--meq-border);
        padding: 6px;
        display: flex;
        flex-direction: column;
        gap: 6px;
      }
      .meq-meters-grid {
        display: grid;
        grid-template-columns: repeat(3, 1fr);
        gap: 4px;
        height: 158px;
        background: var(--meq-well);
        border: 1px solid var(--meq-border);
        border-radius: 3px;
        padding: 5px 4px 4px;
      }
      .meq-meter-col {
        display: flex;
        flex-direction: column;
        align-items: center;
        gap: 2px;
        height: 100%;
      }
      .meq-meter-lbl {
        font-size: 9px;
        font-weight: 700;
        color: var(--meq-muted);
      }
      .meq-meter-bars {
        flex: 1;
        width: 100%;
        display: flex;
        justify-content: center;
        gap: 2px;
        background: #0c161c;
        border-radius: 2px;
        padding: 2px;
        position: relative;
        overflow: hidden;
      }
      .meq-meter-bar {
        width: 7px;
        height: 100%;
        background: #16262f;
        position: relative;
        border-radius: 1px;
        overflow: hidden;
      }
      .meq-meter-fill {
        position: absolute;
        left: 0;
        right: 0;
        bottom: 0;
        height: 0%;
        background: linear-gradient(to top, #13792f 0%, #52b838 68%, #e2a43b 86%, #d94c4c 100%);
      }
      .meq-meter-fill.gr {
        top: 0;
        bottom: auto;
        background: linear-gradient(to bottom, #dfa1a2, #d4793b);
      }
      .meq-meter-val {
        font-size: 9px;
        font-variant-numeric: tabular-nums;
        color: #cfe0ea;
      }
      .meq-utils-hdr {
        font-size: 10px;
        font-weight: 700;
        letter-spacing: 0.6px;
        color: var(--meq-muted);
        text-transform: uppercase;
        display: flex;
        justify-content: space-between;
        align-items: center;
      }
      .meq-mods-grid {
        display: grid;
        grid-template-columns: 1fr 1fr;
        gap: 4px;
      }
      .meq-mod-btn {
        display: flex;
        align-items: center;
        gap: 4px;
        background: var(--meq-btn);
        border: 1px solid var(--meq-border);
        border-radius: 3px;
        padding: 4px 5px;
        cursor: pointer;
        color: var(--meq-text);
        font-size: 10px;
        font-weight: 700;
        min-height: 26px;
      }
      .meq-mod-btn.selected {
        border-color: var(--meq-sky);
        background: #274352;
      }
      .meq-led {
        width: 9px;
        height: 9px;
        border-radius: 50%;
        background: #2a3b44;
        border: 1px solid #48616e;
        flex-shrink: 0;
        cursor: pointer;
      }
      .meq-led.on {
        background: #14c93b;
        border-color: #82f799;
        box-shadow: 0 0 6px rgba(20, 201, 59, 0.75);
      }
      .meq-led.rec-red {
        background: #e03c3c;
        border-color: #ff9c9c;
        box-shadow: 0 0 6px rgba(224, 60, 60, 0.85);
      }
      .meq-led.rec-green {
        background: #18cf4a;
        border-color: #9cffb4;
        box-shadow: 0 0 6px rgba(24, 207, 74, 0.85);
      }
      .meq-pitch-badge {
        background: var(--meq-well);
        border: 1px solid var(--meq-border);
        border-radius: 3px;
        padding: 4px 6px;
        font-size: 10px;
        color: var(--meq-sky);
        font-weight: 600;
        text-align: center;
        font-variant-numeric: tabular-nums;
      }
      /* Modulator Inspector */
      .meq-mod-inspector {
        background: #192b35;
        border-bottom: 1px solid var(--meq-border);
        padding: 8px 10px;
        display: none;
        flex-direction: column;
        gap: 6px;
      }
      .meq-mod-inspector.open { display: flex; }
      .meq-mod-row {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        gap: 6px;
      }
      .meq-ctrl-grp {
        display: inline-flex;
        align-items: center;
        gap: 4px;
        background: var(--meq-well);
        border: 1px solid var(--meq-border);
        border-radius: 3px;
        padding: 3px 6px;
        font-size: 10px;
      }
      /* Panel Headers (Row 5 & Row 6) */
      .meq-panel {
        border-bottom: 1px solid var(--meq-border);
        background: var(--meq-panel-bg);
      }
      .meq-panel:last-child { border-bottom: none; }
      .meq-panel-hdr {
        background: var(--meq-panel-hdr);
        padding: 5px 10px;
        display: flex;
        align-items: center;
        justify-content: space-between;
        flex-wrap: wrap;
        gap: 6px;
      }
      .meq-panel-title {
        display: inline-flex;
        align-items: center;
        gap: 6px;
        font-size: 11px;
        font-weight: 800;
        letter-spacing: 0.6px;
        color: #eef5f8;
        cursor: pointer;
        background: none;
        border: none;
        padding: 2px 4px;
      }
      .meq-panel-body.collapsed { display: none; }
      /* Row 5: 8x7 BANDS Matrix */
      .meq-matrix-scroll {
        overflow-x: auto;
        background: #132028;
        padding: 6px 8px;
      }
      .meq-matrix {
        width: 100%;
        min-width: 640px;
        border-collapse: collapse;
        table-layout: fixed;
      }
      .meq-matrix th, .meq-matrix td {
        border: 1px solid #243945;
        padding: 2px 3px;
        text-align: center;
        vertical-align: middle;
      }
      .meq-matrix th.meq-row-lbl {
        width: 78px;
        text-align: left;
        padding-left: 6px;
        background: #192b35;
        color: #b7cad4;
        font-size: 10px;
        font-weight: 700;
      }
      .meq-band-hdr {
        display: flex;
        align-items: center;
        justify-content: space-between;
        gap: 4px;
        padding: 3px 6px;
        border-radius: 3px;
        cursor: pointer;
        font-weight: 800;
        font-size: 11px;
        color: #fff;
        border: 1px solid transparent;
      }
      .meq-band-hdr.disabled {
        opacity: 0.42;
      }
      .meq-band-hdr.selected {
        outline: 2px solid #ffffff;
        outline-offset: -1px;
      }
      .meq-band-pwr {
        width: 14px;
        height: 14px;
        border-radius: 50%;
        border: 1px solid rgba(255,255,255,0.65);
        background: rgba(0,0,0,0.35);
        color: #fff;
        font-size: 9px;
        display: inline-flex;
        align-items: center;
        justify-content: center;
        cursor: pointer;
        padding: 0;
      }
      .meq-band-pwr.on {
        background: #008e1c;
        border-color: #a9f5b8;
      }
      .meq-mcell-bar {
        position: relative;
        height: 20px;
        background: #0f1a20;
        border-radius: 2px;
        overflow: hidden;
        cursor: ns-resize;
        touch-action: none;
        display: flex;
        align-items: center;
        justify-content: center;
      }
      .meq-mcell-bar.dimmed { opacity: 0.42; }
      .meq-mcell-fill {
        position: absolute;
        top: 0;
        bottom: 0;
        pointer-events: none;
        opacity: 0.65;
      }
      .meq-mcell-txt {
        position: relative;
        z-index: 1;
        font-size: 10px;
        font-weight: 600;
        font-variant-numeric: tabular-nums;
        color: #eef5f8;
        text-shadow: 0 1px 2px rgba(0,0,0,0.9);
      }
      .meq-mcell-select {
        width: 100%;
        background: #0f1a20;
        color: #e4eff5;
        border: none;
        font-size: 10px;
        font-weight: 600;
        padding: 2px;
        height: 20px;
        cursor: pointer;
      }
      /* Deep Band Inspector */
      .meq-inspector {
        background: #172731;
        border-top: 1px solid var(--meq-border);
        padding: 8px 10px;
        display: flex;
        flex-direction: column;
        gap: 8px;
      }
      .meq-insp-top {
        display: flex;
        align-items: center;
        justify-content: space-between;
        flex-wrap: wrap;
        gap: 6px;
      }
      .meq-insp-tabs {
        display: inline-flex;
        gap: 4px;
        flex-wrap: wrap;
      }
      .meq-insp-grid {
        display: grid;
        grid-template-columns: repeat(auto-fill, minmax(150px, 1fr));
        gap: 6px;
      }
      .meq-param-box {
        background: var(--meq-well);
        border: 1px solid var(--meq-border);
        border-radius: 3px;
        padding: 5px 7px;
        display: flex;
        flex-direction: column;
        gap: 4px;
      }
      .meq-param-head {
        display: flex;
        justify-content: space-between;
        align-items: center;
        font-size: 10px;
        color: var(--meq-muted);
        font-weight: 700;
      }
      .meq-param-val {
        color: var(--meq-text);
        font-variant-numeric: tabular-nums;
      }
      .meq-range {
        width: 100%;
        accent-color: var(--meq-sky);
        cursor: pointer;
        margin: 0;
      }
      .meq-harm-grid {
        display: inline-flex;
        gap: 3px;
      }
      .meq-det-meter {
        height: 12px;
        background: #0c151a;
        border: 1px solid var(--meq-border);
        border-radius: 2px;
        overflow: hidden;
        position: relative;
      }
      .meq-det-meter-fill {
        height: 100%;
        width: 0%;
        background: linear-gradient(to right, #13792f, #7ab0cc, #dfa1a2);
      }
      /* Row 6: Automatic Equalizer */
      .meq-autoeq-body {
        padding: 8px 10px;
        display: flex;
        flex-direction: column;
        gap: 6px;
        background: #15242c;
      }
      .meq-autoeq-row {
        display: flex;
        align-items: center;
        flex-wrap: wrap;
        gap: 6px;
      }
      .meq-file-lbl {
        position: relative;
        overflow: hidden;
      }
      .meq-file-lbl input[type="file"] {
        position: absolute;
        inset: 0;
        opacity: 0;
        cursor: pointer;
      }
      /* Responsive Mobile */
      @media (max-width: 820px) {
        .meq-knob-strip {
          grid-template-columns: repeat(3, 1fr);
        }
        .meq-bar-strip {
          grid-template-columns: 1fr;
          gap: 6px;
        }
        .meq-stage {
          grid-template-columns: 1fr;
        }
        .meq-canvas-wrap {
          height: 270px;
          min-height: 240px;
        }
        .meq-side-panel {
          border-left: none;
          border-top: 1px solid var(--meq-border);
        }
        .meq-meters-grid {
          height: 110px;
        }
      }
      .meq-root .knob-widget {
        display: inline-flex;
        flex-direction: column;
        align-items: center;
        gap: 3px;
      }
      .meq-root .knob-dial {
        position: relative;
        cursor: ns-resize;
        outline: none;
      }
      .meq-root .knob-svg {
        width: 100%;
        height: 100%;
        display: block;
      }
      .meq-root .knob-track-bg {
        fill: none;
        stroke: #243844;
        stroke-width: 4;
        stroke-linecap: round;
      }
      .meq-root .knob-track-val {
        fill: none;
        stroke-width: 4;
        stroke-linecap: round;
      }
      .meq-root .knob-mod-ring {
        fill: none;
        stroke-width: 2;
        stroke-linecap: round;
      }
      .meq-root .knob-cap {
        fill: #1b2d37;
        stroke: #365263;
        stroke-width: 1.5;
      }
      .meq-root .knob-label {
        font-size: 9px;
        font-weight: 700;
        color: #9db4c0;
        letter-spacing: 0.4px;
        text-transform: uppercase;
      }
      .meq-root .knob-value {
        font-size: 10px;
        font-weight: 600;
        color: #e4eff5;
        font-variant-numeric: tabular-nums;
      }
    `;
    document.head.appendChild(styleEl);
  }

  // ---------------------------------------------------------------------------
  // 2. Authoritative Locked Constants & Param Accessors
  // ---------------------------------------------------------------------------
  const PID = {
    enabled: PARAM_ID?.EQ_ENABLED ?? 400,
    dryWet: PARAM_ID?.EQ_DRY_WET ?? 401,
    shiftSt: PARAM_ID?.EQ_SHIFT_ST ?? 402,
    inputGain: PARAM_ID?.EQ_INPUT_GAIN_DB ?? 403,
    outputGain: PARAM_ID?.EQ_OUTPUT_GAIN_DB ?? 404,
    softSat: PARAM_ID?.EQ_SOFT_SAT ?? 405,
    analog: PARAM_ID?.EQ_ANALOG ?? 406,
    smoothness: PARAM_ID?.EQ_SMOOTHNESS_PCT ?? 407,
    nonlinearGain: PARAM_ID?.EQ_NONLINEAR_GAIN ?? 408,
    msMode: PARAM_ID?.EQ_MS_MODE ?? 409,
    agc: PARAM_ID?.EQ_AGC ?? 410,
    safetyLimiter: PARAM_ID?.EQ_SAFETY_LIMITER ?? 411,
    hpEnabled: PARAM_ID?.EQ_HP_ENABLED ?? 412,
    hpFreq: PARAM_ID?.EQ_HP_FREQ ?? 413,
    hpSlope: PARAM_ID?.EQ_HP_SLOPE_DB ?? 414,
    lpEnabled: PARAM_ID?.EQ_LP_ENABLED ?? 415,
    lpFreq: PARAM_ID?.EQ_LP_FREQ ?? 416,
    lpSlope: PARAM_ID?.EQ_LP_SLOPE_DB ?? 417,
    autoListenActive: PARAM_ID?.EQ_AUTO_LISTEN_ACTIVE ?? 418,
    autoListenFreq: PARAM_ID?.EQ_AUTO_LISTEN_FREQ ?? 419,
    autoListenQ: PARAM_ID?.EQ_AUTO_LISTEN_Q ?? 420,
    maxBands: PARAM_ID?.EQ_AUTO_EQ_MAX_BANDS ?? 421,
    analyzerPaused: PARAM_ID?.EQ_ANALYZER_PAUSED ?? 422,
  };

  const ACT = {
    equalize: EQ_ACTION?.EQUALIZE ?? 0,
    separate: EQ_ACTION?.SEPARATE ?? 1,
    removeResonances: EQ_ACTION?.REMOVE_RESONANCES ?? 2,
    toggleAnalyzeSource: EQ_ACTION?.TOGGLE_ANALYZE_SOURCE ?? 3,
    toggleAnalyzeTarget: EQ_ACTION?.TOGGLE_ANALYZE_TARGET ?? 4,
    swapSourceTarget: EQ_ACTION?.SWAP_SOURCE_TARGET ?? 5,
    resetAnalysis: EQ_ACTION?.RESET_ANALYSIS ?? 6,
    swapGains: EQ_ACTION?.SWAP_GAINS ?? 7,
    invertGains: EQ_ACTION?.INVERT_GAINS ?? 8,
    resetBands: EQ_ACTION?.RESET_BANDS ?? 9,
    profileBase: EQ_ACTION?.LOAD_PROFILE_0 ?? 10,
  };

  const bPid = (b, k) => (typeof eqBandParam === 'function' ? eqBandParam(b, k) : 500 + b * 30 + k);
  const hFundPid = (b) => (typeof eqHarmDynFundParam === 'function' ? eqHarmDynFundParam(b) : 710 + b);
  const mPid = (m, k) => (typeof eqModParam === 'function' ? eqModParam(m, k) : 720 + m * 8 + k);

  const BAND_COLORS = Array.isArray(EQ_BAND_COLORS) && EQ_BAND_COLORS.length >= 7
    ? EQ_BAND_COLORS
    : ['#8f6ce0', '#4f7be6', '#2fa3c4', '#3ca668', '#89b842', '#c99c3c', '#cf5955'];

  const FILTER_NAMES = Array.isArray(EQ_FILTER_TYPE_NAMES) && EQ_FILTER_TYPE_NAMES.length >= 14
    ? EQ_FILTER_TYPE_NAMES
    : [
        'Peak', 'Low-Shelf', 'High-Shelf', 'Res Low-Shelf', 'Res High-Shelf',
        'Band-Shelf', 'Band-Shelf Steep', 'High-Pass', 'Low-Pass',
        'HP 1-Pole', 'LP 1-Pole', 'Band-Pass', 'Notch', 'Tilt',
      ];

  const SOURCE_PROFILES = Array.isArray(EQ_SOURCE_PROFILES) && EQ_SOURCE_PROFILES.length >= 5
    ? EQ_SOURCE_PROFILES
    : ['Club Sub Bass', 'Neuro / DnB Bass', 'Modern Trap 808', 'Warm Analog Moog', 'Pink Reference (-3dB/oct)'];

  const DETECTOR_MODES = Array.isArray(EQ_DETECTOR_MODES) && EQ_DETECTOR_MODES.length >= 3
    ? EQ_DETECTOR_MODES
    : ['Filtered Comp', 'Filtered', 'Entire Spectrum'];

  const TRANSFER_SHAPES = Array.isArray(EQ_TRANSFER_SHAPES) && EQ_TRANSFER_SHAPES.length >= 3
    ? EQ_TRANSFER_SHAPES
    : ['Linear', 'Squared', 'Logarithmic'];

  const MOD_TYPES = Array.isArray(EQ_MOD_TYPES) && EQ_MOD_TYPES.length >= 5
    ? EQ_MOD_TYPES
    : ['Off', 'LFO', 'Follower', 'PitchTrack', 'Random'];

  const MOD_TARGETS = Array.isArray(EQ_MOD_TARGETS) && EQ_MOD_TARGETS.length >= 4
    ? EQ_MOD_TARGETS
    : ['Band Freq', 'Band Gain', 'Dyn Gain', 'Band Q'];

  const BAND_CHANNELS_BASE = Array.isArray(EQ_BAND_CHANNELS) && EQ_BAND_CHANNELS.length > 0
    ? EQ_BAND_CHANNELS
    : ['L+R / M+S', 'Left / Mid', 'Right / Side'];

  // Slope choices of the engine (dynamic_eq EDGE_SLOPES_DB / BAND_SLOPES_DB)
  const EDGE_SLOPES = EQ_EDGE_SLOPES;
  const BAND_SLOPES = EQ_BAND_SLOPES;

  // ALL 28 Melda Area Guide Presets
  const AREA_PRESETS = [
    'Empty',
    'Drums',
    'Frequencies',
    'Octaves',
    'Keyboard 1 (top)',
    'Keyboard 2 (top)',
    'Keyboard 3 (top)',
    'Keyboard 1 (bottom)',
    'Keyboard 2 (bottom)',
    'Keyboard 3 (bottom)',
    'Kick',
    'Snare',
    'Hihat',
    'Cymbal',
    'Toms',
    'Acoustic Guitar',
    'Electric Guitar',
    'Bass Guitar',
    'Organ',
    'Piano',
    'Brass',
    'Strings',
    'Vocal Male',
    'Vocal Female',
    'Sax',
    'Synth Lead',
    'Synth Bass',
    'Instruments',
  ];

  const AREA_BOXES = {
    'Drums': [
      [35, 95, 'Kick Sub/Body', 'rgba(184,59,57,0.16)'],
      [110, 260, 'Snare Body / Toms', 'rgba(201,156,60,0.15)'],
      [400, 900, 'Boxiness / Honk', 'rgba(137,184,66,0.14)'],
      [1500, 4500, 'Kick Click / Snap', 'rgba(47,163,196,0.14)'],
      [6000, 15000, 'Hats / Cymbals', 'rgba(143,108,224,0.14)'],
    ],
    'Frequencies': [
      [20, 60, 'Sub Bass', 'rgba(143,108,224,0.14)'],
      [60, 250, 'Bass', 'rgba(79,123,230,0.14)'],
      [250, 500, 'Low Mid', 'rgba(47,163,196,0.14)'],
      [500, 2000, 'Midrange', 'rgba(60,166,104,0.14)'],
      [2000, 6000, 'Presence', 'rgba(201,156,60,0.14)'],
      [6000, 20000, 'Brilliance / Air', 'rgba(207,89,85,0.14)'],
    ],
    'Kick': [
      [28, 55, 'Sub Weight', 'rgba(184,59,57,0.18)'],
      [55, 110, 'Punch', 'rgba(201,156,60,0.16)'],
      [220, 450, 'Cardboard Mud', 'rgba(137,184,66,0.14)'],
      [2200, 5500, 'Beater Click', 'rgba(47,163,196,0.15)'],
    ],
    'Snare': [
      [120, 250, 'Fundamental Body', 'rgba(184,59,57,0.17)'],
      [400, 800, 'Ring / Box', 'rgba(201,156,60,0.14)'],
      [1800, 4000, 'Crack', 'rgba(60,166,104,0.15)'],
      [6000, 12000, 'Snare Wires', 'rgba(79,123,230,0.15)'],
    ],
    'Hihat': [
      [200, 500, 'Bleed Cut', 'rgba(207,89,85,0.12)'],
      [1500, 4500, 'Stick Attack', 'rgba(201,156,60,0.15)'],
      [6500, 16000, 'Sizzle / Sheen', 'rgba(47,163,196,0.16)'],
    ],
    'Cymbal': [
      [300, 800, 'Gong / Wash', 'rgba(201,156,60,0.14)'],
      [2500, 6000, 'Ping / Harsh', 'rgba(207,89,85,0.15)'],
      [7500, 18000, 'Shimmer / Air', 'rgba(79,123,230,0.16)'],
    ],
    'Toms': [
      [75, 180, 'Floor / Rack Body', 'rgba(184,59,57,0.17)'],
      [300, 650, 'Boxy Mid', 'rgba(201,156,60,0.14)'],
      [2500, 5500, 'Skin Attack', 'rgba(47,163,196,0.15)'],
    ],
    'Acoustic Guitar': [
      [80, 180, 'Body Boom', 'rgba(201,156,60,0.15)'],
      [200, 500, 'Warmth', 'rgba(60,166,104,0.15)'],
      [2000, 5000, 'Pick / Clarity', 'rgba(47,163,196,0.15)'],
      [8000, 15000, 'Sparkle', 'rgba(143,108,224,0.14)'],
    ],
    'Electric Guitar': [
      [90, 220, 'Chug / Thump', 'rgba(207,89,85,0.16)'],
      [350, 900, 'Mid Thickness', 'rgba(201,156,60,0.15)'],
      [1500, 4500, 'Bite / Crunch', 'rgba(60,166,104,0.16)'],
      [5000, 9000, 'Fizz Zone', 'rgba(143,108,224,0.14)'],
    ],
    'Bass Guitar': [
      [35, 80, 'Fundamental Sub', 'rgba(143,108,224,0.16)'],
      [80, 200, 'Warmth / Weight', 'rgba(79,123,230,0.16)'],
      [250, 550, 'Mud', 'rgba(201,156,60,0.14)'],
      [700, 1800, 'Growl / Finger', 'rgba(60,166,104,0.16)'],
      [2200, 4800, 'String Clank', 'rgba(47,163,196,0.15)'],
    ],
    'Organ': [
      [50, 180, 'Pedal Bass', 'rgba(143,108,224,0.15)'],
      [300, 1200, 'Drawbar Body', 'rgba(60,166,104,0.15)'],
      [2000, 5500, 'Key Click / Horn', 'rgba(201,156,60,0.15)'],
    ],
    'Piano': [
      [40, 160, 'Low Resonance', 'rgba(79,123,230,0.14)'],
      [250, 700, 'Warmth', 'rgba(60,166,104,0.14)'],
      [1500, 4500, 'Hammer Attack', 'rgba(201,156,60,0.15)'],
      [6000, 14000, 'Air', 'rgba(47,163,196,0.14)'],
    ],
    'Brass': [
      [120, 350, 'Horn Body', 'rgba(201,156,60,0.15)'],
      [700, 2000, 'Honk / Bite', 'rgba(207,89,85,0.15)'],
      [2500, 6500, 'Blare / Presence', 'rgba(137,184,66,0.14)'],
    ],
    'Strings': [
      [140, 350, 'Cello / Warmth', 'rgba(60,166,104,0.15)'],
      [600, 1500, 'Nasal', 'rgba(201,156,60,0.14)'],
      [2500, 6000, 'Bow Rosin', 'rgba(47,163,196,0.15)'],
      [7000, 15000, 'Silk / Air', 'rgba(143,108,224,0.15)'],
    ],
    'Vocal Male': [
      [90, 200, 'Chest', 'rgba(79,123,230,0.15)'],
      [300, 650, 'Mud', 'rgba(201,156,60,0.14)'],
      [2000, 5000, 'Presence', 'rgba(60,166,104,0.16)'],
      [6000, 11000, 'Sibilance', 'rgba(207,89,85,0.15)'],
    ],
    'Vocal Female': [
      [160, 320, 'Fundamental', 'rgba(79,123,230,0.15)'],
      [400, 900, 'Warmth', 'rgba(60,166,104,0.14)'],
      [2500, 5500, 'Presence', 'rgba(47,163,196,0.16)'],
      [6500, 12000, 'De-Ess / Air', 'rgba(207,89,85,0.15)'],
    ],
    'Sax': [
      [160, 420, 'Warmth', 'rgba(201,156,60,0.15)'],
      [900, 2200, 'Reed Honk', 'rgba(207,89,85,0.15)'],
      [3000, 7000, 'Edge / Breath', 'rgba(47,163,196,0.15)'],
    ],
    'Synth Lead': [
      [180, 450, 'Body', 'rgba(79,123,230,0.14)'],
      [800, 2400, 'Cut / Nasal', 'rgba(201,156,60,0.15)'],
      [2500, 7500, 'Presence / Saw', 'rgba(60,166,104,0.16)'],
      [8000, 18000, 'Air / Shimmer', 'rgba(143,108,224,0.14)'],
    ],
    'Synth Bass': [
      [28, 65, 'Sub Fundamental', 'rgba(143,108,224,0.18)'],
      [65, 140, 'Bass Punch', 'rgba(79,123,230,0.17)'],
      [180, 400, 'Mud Pocket', 'rgba(201,156,60,0.15)'],
      [700, 2500, 'Reese / FM Growl', 'rgba(60,166,104,0.16)'],
      [3000, 8000, 'Crisp Harmonics', 'rgba(47,163,196,0.15)'],
    ],
    'Instruments': [
      [30, 80, 'Kick / Sub', 'rgba(184,59,57,0.15)'],
      [80, 220, 'Bass / Snare', 'rgba(201,156,60,0.14)'],
      [250, 700, 'Guitars / Warm', 'rgba(137,184,66,0.14)'],
      [800, 2800, 'Vocals / Keys', 'rgba(60,166,104,0.14)'],
      [3000, 7500, 'Presence / Bite', 'rgba(47,163,196,0.14)'],
      [8000, 18000, 'Hats / Air', 'rgba(143,108,224,0.14)'],
    ],
  };

  // Helper formatters
  const fmtFreq = (hz) => (hz >= 1000 ? `${(hz / 1000).toFixed(hz >= 10000 ? 1 : 2)} kHz` : `${hz.toFixed(hz < 100 ? 1 : 0)} Hz`);
  const fmtDb = (db) => `${db >= 0 ? '+' : ''}${db.toFixed(1)} dB`;
  const fmtThresh = (db) => (db <= -59.5 ? 'Silence' : `${db.toFixed(1)} dB`);
  const fmtMs = (ms) => (ms <= 0.05 ? 'Auto' : `${ms < 10 ? ms.toFixed(1) : Math.round(ms)} ms`);
  const linToDb = (v) => (v <= 1e-5 ? -96 : Math.max(-96, 20 * Math.log10(v)));
  const noteName = (hz) => (typeof freqToNoteName === 'function' ? freqToNoteName(hz) : `${Math.round(hz)}Hz`);

  // ---------------------------------------------------------------------------
  // 3. UI Local State
  // ---------------------------------------------------------------------------
  let selectedBand = 0;
  let selectedInspectorTab = 'Filter'; // 'Filter' | 'Dynamics' | 'Harmonics'
  let selectedModIdx = null; // 0..3 or null
  let phoneMode = false;
  let phoneSyncHook = null;
  let bandsCollapsed = false;
  let autoEqCollapsed = false;
  let analyzerOn = true;
  let fillOn = true;
  let rainbowOn = false;
  let sonogramOn = false;
  let bandGraphsOn = true;
  let autoListenArmed = false;
  let activeAreaPreset = 'Empty';
  let storeSlotArmed = false;
  let uploadStatusText = '';
  let suppressRefresh = false;
  let lastMsModeForChannel = null;

  const setEqParam = (id, val) => {
    suppressRefresh = true;
    try {
      engine.setParam(id, val);
    } finally {
      suppressRefresh = false;
    }
  };

  // Drag / hover state on EQ Canvas
  let dragState = null; // { kind: 'band'|'whisker'|'qLeft'|'qRight'|'hp'|'lp', bandIdx, startX, startY, startVal, startVal2 }
  let hoverInfo = null; // { kind, bandIdx, freq, db, x, y }
  let lastTapTime = 0;
  let lastTapKey = '';
  let listenSnapshot = null;

  // Offscreen sonogram buffer
  let sonoCanvas = null;
  let sonoCtx = null;
  if (typeof document !== 'undefined') {
    sonoCanvas = document.createElement('canvas');
    sonoCanvas.width = 320;
    sonoCanvas.height = 128;
    sonoCtx = sonoCanvas.getContext('2d');
    if (sonoCtx) {
      sonoCtx.fillStyle = 'rgba(20, 38, 48, 0.0)';
      sonoCtx.clearRect(0, 0, sonoCanvas.width, sonoCanvas.height);
    }
  }

  // Latest telemetry cache for interactive canvas redraws when paused or dragging
  let lastTelemetry = null;
  let plotRect = { x: 40, y: 14, w: 400, h: 260 };

  // ---------------------------------------------------------------------------
  // 4. Build DOM Structure
  // ---------------------------------------------------------------------------
  container.innerHTML = '';
  const root = document.createElement('div');
  root.className = 'meq-root';
  container.appendChild(root);

  // --- Row 1: Titlebar ---
  const titlebar = document.createElement('div');
  titlebar.className = 'meq-titlebar';
  root.appendChild(titlebar);

  const brand = document.createElement('div');
  brand.className = 'meq-brand';
  brand.innerHTML = `<span class="meq-logo-m" aria-hidden="true"></span><span class="meq-title-txt">MAutoDynamicEq</span><span class="meq-ver-tag">v17</span>`;
  titlebar.appendChild(brand);

  const btnBypass = document.createElement('button');
  btnBypass.type = 'button';
  btnBypass.className = 'meq-btn';
  btnBypass.title = 'EQ Active / Bypass (Param 400)';
  brand.appendChild(btnBypass);

  const btnAgc = document.createElement('button');
  btnAgc.type = 'button';
  btnAgc.className = 'meq-btn';
  btnAgc.textContent = 'AGC';
  btnAgc.title = 'Automatic Gain Compensation (Param 410)';
  brand.appendChild(btnAgc);

  const btnLimiter = document.createElement('button');
  btnLimiter.type = 'button';
  btnLimiter.className = 'meq-btn';
  btnLimiter.textContent = 'Safety Limiter';
  btnLimiter.title = 'Brickwall 0 dB Safety Limiter (Param 411)';
  brand.appendChild(btnLimiter);

  const btnMs = document.createElement('button');
  btnMs.type = 'button';
  btnMs.className = 'meq-btn';
  btnMs.textContent = 'M/S';
  btnMs.title = 'Mid / Side Processing Mode (Param 409)';
  brand.appendChild(btnMs);

  const utilsGroup = document.createElement('div');
  utilsGroup.className = 'meq-utils-group';
  titlebar.appendChild(utilsGroup);

  const slotsWrap = document.createElement('div');
  slotsWrap.className = 'meq-slots';
  const slotBtns = [];
  ['A', 'B', 'C', 'D', 'E', 'F', 'G', 'H'].forEach((letter, idx) => {
    const sb = document.createElement('button');
    sb.type = 'button';
    sb.className = 'meq-slot-btn';
    sb.textContent = letter;
    sb.title = `Slot ${letter} (Click to load, Shift+Click or Store to save)`;
    sb.addEventListener('click', (ev) => {
      if (storeSlotArmed || ev.shiftKey) {
        engine.saveSlot?.(idx);
        storeSlotArmed = false;
        btnStoreSlot.classList.remove('active-amber');
      } else {
        engine.loadSlot?.(idx);
      }
      syncAll();
    });
    slotsWrap.appendChild(sb);
    slotBtns.push(sb);
  });
  utilsGroup.appendChild(slotsWrap);

  const btnStoreSlot = document.createElement('button');
  btnStoreSlot.type = 'button';
  btnStoreSlot.className = 'meq-btn';
  btnStoreSlot.textContent = 'Store';
  btnStoreSlot.title = 'Arm next A–H click to store current state';
  btnStoreSlot.addEventListener('click', () => {
    storeSlotArmed = !storeSlotArmed;
    btnStoreSlot.classList.toggle('active-amber', storeSlotArmed);
  });
  utilsGroup.appendChild(btnStoreSlot);

  const btnAB = document.createElement('button');
  btnAB.type = 'button';
  btnAB.className = 'meq-btn';
  btnAB.textContent = 'A/B';
  btnAB.title = 'Compare A/B slots';
  btnAB.addEventListener('click', () => {
    engine.toggleAB?.();
    syncAll();
  });
  utilsGroup.appendChild(btnAB);

  const btnUndo = document.createElement('button');
  btnUndo.type = 'button';
  btnUndo.className = 'meq-btn';
  btnUndo.textContent = 'Undo';
  btnUndo.addEventListener('click', () => {
    engine.undo?.();
    syncAll();
  });
  utilsGroup.appendChild(btnUndo);

  const btnRedo = document.createElement('button');
  btnRedo.type = 'button';
  btnRedo.className = 'meq-btn';
  btnRedo.textContent = 'Redo';
  btnRedo.addEventListener('click', () => {
    engine.redo?.();
    syncAll();
  });
  utilsGroup.appendChild(btnRedo);

  const btnLockTop = document.createElement('button');
  btnLockTop.type = 'button';
  btnLockTop.className = 'meq-btn';
  btnLockTop.textContent = 'Lock';
  btnLockTop.title = 'Lock / Unlock EQ Parameters across preset changes';
  utilsGroup.appendChild(btnLockTop);

  // --- Row 2: 6 Global Knobs + 2 Horizontal Bars ---
  const knobStrip = document.createElement('div');
  knobStrip.className = 'meq-knob-strip';
  root.appendChild(knobStrip);

  const makeTopKnob = (pid, opts) => {
    const slot = document.createElement('div');
    slot.className = 'meq-knob-slot';
    knobStrip.appendChild(slot);
    if (typeof createKnob === 'function') {
      return registerModKnob(pid, createKnob(slot, {
        ...opts,
        value: engine.getParam(pid),
        onStart: () => engine.pushUndo?.(),
        onChange: (v) => {
          setEqParam(pid, v);
          drawCanvas();
        },
      }));
    }
    // Defensive fallback if createKnob unavailable
    const inp = document.createElement('input');
    inp.type = 'range';
    inp.min = String(opts.min);
    inp.max = String(opts.max);
    inp.step = 'any';
    inp.value = String(engine.getParam(pid));
    inp.addEventListener('input', () => setEqParam(pid, parseFloat(inp.value)));
    slot.appendChild(inp);
    return { el: slot, setValue: (v) => { inp.value = String(v); }, getValue: () => parseFloat(inp.value) };
  };

  const knobDryWet = makeTopKnob(PID.dryWet, {
    label: 'DRY/WET', min: 0, max: 1, defaultVal: 1, unit: '%', color: '#008e1c',
    format: (v) => `${(v * 100).toFixed(1)}%`,
  });
  const knobShift = makeTopKnob(PID.shiftSt, {
    label: 'SHIFT', min: -24, max: 24, defaultVal: 0, unit: 'st', color: '#7ab0cc',
    format: (v) => `${v >= 0 ? '+' : ''}${v.toFixed(1)} st`,
  });
  const knobInput = makeTopKnob(PID.inputGain, {
    label: 'INPUT', min: -24, max: 24, defaultVal: 0, unit: 'dB', color: '#3ca668',
    format: (v) => `${v >= 0 ? '+' : ''}${v.toFixed(2)} dB`,
  });
  const knobOutput = makeTopKnob(PID.outputGain, {
    label: 'OUTPUT', min: -24, max: 24, defaultVal: 0, unit: 'dB', color: '#3ca668',
    format: (v) => `${v >= 0 ? '+' : ''}${v.toFixed(2)} dB`,
  });
  const knobSaturation = makeTopKnob(PID.softSat, {
    label: 'SATURATION', min: 0, max: 1, defaultVal: 0, unit: '%', color: '#dfa1a2',
    format: (v) => `${(v * 100).toFixed(1)}%`,
  });
  const knobAnalog = makeTopKnob(PID.analog, {
    label: 'ANALOG', min: 0, max: 1, defaultVal: 0, unit: '%', color: '#dfa1a2',
    format: (v) => `${(v * 100).toFixed(1)}%`,
  });

  const barStrip = document.createElement('div');
  barStrip.className = 'meq-bar-strip';
  root.appendChild(barStrip);

  const createHorizBar = (label, pid, min, max, defVal, fillColor, fmtFn) => {
    const bar = document.createElement('div');
    bar.className = 'meq-hbar';
    const fill = document.createElement('div');
    fill.className = 'meq-hbar-fill';
    fill.style.background = fillColor;
    const lbl = document.createElement('span');
    lbl.className = 'meq-hbar-lbl';
    lbl.textContent = label;
    const valEl = document.createElement('span');
    valEl.className = 'meq-hbar-val';
    bar.append(fill, lbl, valEl);
    barStrip.appendChild(bar);

    const updateFromNorm = (norm) => {
      const clamped = Math.max(0, Math.min(1, norm));
      const v = min + clamped * (max - min);
      setEqParam(pid, v);
      render(v);
    };
    const render = (v) => {
      const pct = Math.max(0, Math.min(1, (v - min) / (max - min))) * 100;
      fill.style.width = `${pct}%`;
      valEl.textContent = fmtFn(v);
    };

    let dragging = false;
    bar.addEventListener('pointerdown', (e) => {
      e.preventDefault();
      bar.setPointerCapture(e.pointerId);
      dragging = true;
      engine.pushUndo?.();
      const r = bar.getBoundingClientRect();
      updateFromNorm((e.clientX - r.left) / Math.max(1, r.width));
    });
    bar.addEventListener('pointermove', (e) => {
      if (!dragging) return;
      const r = bar.getBoundingClientRect();
      updateFromNorm((e.clientX - r.left) / Math.max(1, r.width));
    });
    const endDrag = () => { dragging = false; };
    bar.addEventListener('pointerup', endDrag);
    bar.addEventListener('pointercancel', endDrag);
    bar.addEventListener('dblclick', () => {
      engine.pushUndo?.();
      setEqParam(pid, defVal);
      render(defVal);
    });
    return { sync: () => render(engine.getParam(pid)) };
  };

  const barSmoothness = createHorizBar('Smoothness', PID.smoothness, 0, 20, 5.0, '#008e1c', (v) => `${v.toFixed(1)}%`);
  const barNonlinear = createHorizBar('Nonlinear gain', PID.nonlinearGain, 0, 1, 0.0, '#367598', (v) => `${(v * 100).toFixed(1)}%`);

  // --- Row 3: Graph Header Toolbar ---
  const graphBar = document.createElement('div');
  graphBar.className = 'meq-graph-bar';
  root.appendChild(graphBar);

  // Left HP group
  const hpGrp = document.createElement('div');
  hpGrp.className = 'meq-edge-grp';
  const btnHp = document.createElement('button');
  btnHp.type = 'button';
  btnHp.className = 'meq-btn';
  btnHp.textContent = 'HP';
  const hpFreqLbl = document.createElement('span');
  hpFreqLbl.className = 'meq-edge-freq';
  hpFreqLbl.title = 'Drag horizontally to adjust HP cutoff';
  const selHpSlope = document.createElement('select');
  selHpSlope.className = 'meq-select';
  EDGE_SLOPES.forEach((s) => {
    const o = document.createElement('option');
    o.value = String(s);
    o.textContent = `${s} dB/oct`;
    selHpSlope.appendChild(o);
  });
  hpGrp.append(btnHp, hpFreqLbl, selHpSlope);
  graphBar.appendChild(hpGrp);

  // Center Graph Controls
  const graphCtrls = document.createElement('div');
  graphCtrls.className = 'meq-graph-ctrls';
  graphBar.appendChild(graphCtrls);

  // Areas dropdown (ALL 28 Melda Area Guide Presets)
  const areasWrap = document.createElement('div');
  areasWrap.className = 'meq-areas-wrap';
  const btnAreas = document.createElement('button');
  btnAreas.type = 'button';
  btnAreas.className = 'meq-btn';
  const areasMenu = document.createElement('div');
  areasMenu.className = 'meq-areas-menu';
  const areaButtons = [];
  AREA_PRESETS.forEach((name) => {
    const item = document.createElement('button');
    item.type = 'button';
    item.className = 'meq-area-item';
    item.textContent = name;
    item.addEventListener('click', () => {
      activeAreaPreset = name;
      areasMenu.classList.remove('open');
      syncAreasUi();
      drawCanvas();
    });
    areasMenu.appendChild(item);
    areaButtons.push(item);
  });
  btnAreas.addEventListener('click', (e) => {
    e.stopPropagation();
    areasMenu.classList.toggle('open');
  });
  areasWrap.append(btnAreas, areasMenu);
  graphCtrls.appendChild(areasWrap);

  const btnAutoListen = document.createElement('button');
  btnAutoListen.type = 'button';
  btnAutoListen.className = 'meq-btn';
  btnAutoListen.textContent = 'Auto-listen';
  btnAutoListen.title = 'Audition band frequency while dragging a band (Param 418/419/420)';

  const btnAnalyzer = document.createElement('button');
  btnAnalyzer.type = 'button';
  btnAnalyzer.className = 'meq-btn';
  btnAnalyzer.textContent = 'Analyzer';

  const btnFill = document.createElement('button');
  btnFill.type = 'button';
  btnFill.className = 'meq-btn';
  btnFill.textContent = 'Fill';

  const btnRainbow = document.createElement('button');
  btnRainbow.type = 'button';
  btnRainbow.className = 'meq-btn';
  btnRainbow.textContent = 'Rainbow';

  const btnSonogram = document.createElement('button');
  btnSonogram.type = 'button';
  btnSonogram.className = 'meq-btn';
  btnSonogram.textContent = 'Sonogram';

  const btnPause = document.createElement('button');
  btnPause.type = 'button';
  btnPause.className = 'meq-btn';
  btnPause.textContent = 'Pause';
  btnPause.title = 'Pause FFT Analyzer & Sonogram (Param 422)';

  const btnBandGraphsTop = document.createElement('button');
  btnBandGraphsTop.type = 'button';
  btnBandGraphsTop.className = 'meq-btn';
  btnBandGraphsTop.textContent = 'Band graphs';

  graphCtrls.append(
    btnAutoListen,
    btnAnalyzer,
    btnFill,
    btnRainbow,
    btnSonogram,
    btnPause,
    btnBandGraphsTop
  );

  // Right LP group
  const lpGrp = document.createElement('div');
  lpGrp.className = 'meq-edge-grp';
  const btnLp = document.createElement('button');
  btnLp.type = 'button';
  btnLp.className = 'meq-btn';
  btnLp.textContent = 'LP';
  const lpFreqLbl = document.createElement('span');
  lpFreqLbl.className = 'meq-edge-freq';
  lpFreqLbl.title = 'Drag horizontally to adjust LP cutoff';
  const selLpSlope = document.createElement('select');
  selLpSlope.className = 'meq-select';
  EDGE_SLOPES.forEach((s) => {
    const o = document.createElement('option');
    o.value = String(s);
    o.textContent = `${s} dB/oct`;
    selLpSlope.appendChild(o);
  });
  lpGrp.append(btnLp, lpFreqLbl, selLpSlope);
  graphBar.appendChild(lpGrp);

  // --- Row 4: Interactive EQ Canvas + Right Meters & Mod 1-4 ---
  const stage = document.createElement('div');
  stage.className = 'meq-stage';
  root.appendChild(stage);

  const canvasWrap = document.createElement('div');
  canvasWrap.className = 'meq-canvas-wrap';
  const canvas = document.createElement('canvas');
  canvas.className = 'meq-canvas';
  const hud = document.createElement('div');
  hud.className = 'meq-hud';
  hud.textContent = 'Band 1 | Drag nodes = Freq/Gain | Whisker = Dyn | Wheel = Q | Dbl-click = Enable';
  canvasWrap.append(canvas, hud);
  stage.appendChild(canvasWrap);

  const sidePanel = document.createElement('div');
  sidePanel.className = 'meq-side-panel';
  stage.appendChild(sidePanel);

  // Meters (In L/R, Out L/R, GR)
  const metersGrid = document.createElement('div');
  metersGrid.className = 'meq-meters-grid';
  sidePanel.appendChild(metersGrid);

  const makeMeterCol = (label, stereo, cls) => {
    const col = document.createElement('div');
    col.className = 'meq-meter-col';
    const lbl = document.createElement('div');
    lbl.className = 'meq-meter-lbl';
    lbl.textContent = label;
    const bars = document.createElement('div');
    bars.className = 'meq-meter-bars';
    const fills = [];
    const count = stereo ? 2 : 1;
    for (let i = 0; i < count; i++) {
      const b = document.createElement('div');
      b.className = 'meq-meter-bar';
      const f = document.createElement('div');
      f.className = `meq-meter-fill ${cls || ''}`;
      b.appendChild(f);
      bars.appendChild(b);
      fills.push(f);
    }
    const val = document.createElement('div');
    val.className = 'meq-meter-val';
    val.textContent = '-inf';
    col.append(lbl, bars, val);
    metersGrid.appendChild(col);
    return { fills, val };
  };

  const meterIn = makeMeterCol('In', true, '');
  const meterOut = makeMeterCol('Out', true, '');
  const meterGr = makeMeterCol('GR', false, 'gr');

  const utilsHdr = document.createElement('div');
  utilsHdr.className = 'meq-utils-hdr';
  utilsHdr.innerHTML = '<span>UTILITIES</span><span>MOD 1–4</span>';
  sidePanel.appendChild(utilsHdr);

  const modsGrid = document.createElement('div');
  modsGrid.className = 'meq-mods-grid';
  sidePanel.appendChild(modsGrid);

  const modLedEls = [];
  const modBtnEls = [];
  for (let m = 0; m < 4; m++) {
    const mb = document.createElement('div');
    mb.className = 'meq-mod-btn';
    const led = document.createElement('span');
    led.className = 'meq-led';
    led.title = `Toggle Mod ${m + 1} Enable`;
    const txt = document.createElement('span');
    txt.textContent = `Mod ${m + 1}`;
    mb.append(led, txt);
    led.addEventListener('click', (e) => {
      e.stopPropagation();
      engine.pushUndo?.();
      const cur = engine.getParam(mPid(m, 0)) >= 0.5;
      engine.setParam(mPid(m, 0), cur ? 0 : 1);
      syncModsUi();
    });
    mb.addEventListener('click', () => {
      selectedModIdx = selectedModIdx === m ? null : m;
      syncModsUi();
    });
    modsGrid.appendChild(mb);
    modLedEls.push(led);
    modBtnEls.push(mb);
  }

  const pitchBadge = document.createElement('div');
  pitchBadge.className = 'meq-pitch-badge';
  pitchBadge.textContent = 'Pitch: -- Hz';
  sidePanel.appendChild(pitchBadge);

  // Inline Modulator Inspector
  const modInspector = document.createElement('div');
  modInspector.className = 'meq-mod-inspector';
  root.appendChild(modInspector);

  const modInspHeader = document.createElement('div');
  modInspHeader.className = 'meq-mod-row';
  const modInspTitle = document.createElement('strong');
  modInspTitle.style.color = '#7ab0cc';
  const btnModEnable = document.createElement('button');
  btnModEnable.type = 'button';
  btnModEnable.className = 'meq-btn';
  const modModeBtns = [];
  const modModeWrap = document.createElement('div');
  modModeWrap.className = 'meq-insp-tabs';
  MOD_TYPES.forEach((name, idx) => {
    const b = document.createElement('button');
    b.type = 'button';
    b.className = 'meq-btn';
    b.textContent = name;
    b.addEventListener('click', () => {
      if (selectedModIdx === null) return;
      engine.pushUndo?.();
      engine.setParam(mPid(selectedModIdx, 1), idx);
      syncModsUi();
    });
    modModeWrap.appendChild(b);
    modModeBtns.push(b);
  });
  const btnModClose = document.createElement('button');
  btnModClose.type = 'button';
  btnModClose.className = 'meq-btn';
  btnModClose.textContent = 'Close';
  btnModClose.style.marginLeft = 'auto';
  btnModClose.addEventListener('click', () => {
    selectedModIdx = null;
    syncModsUi();
  });
  modInspHeader.append(modInspTitle, btnModEnable, modModeWrap, btnModClose);

  const modInspControls = document.createElement('div');
  modInspControls.className = 'meq-mod-row';

  const makeModSelect = (label, options, k) => {
    const grp = document.createElement('label');
    grp.className = 'meq-ctrl-grp';
    const sp = document.createElement('span');
    sp.textContent = label;
    const sel = document.createElement('select');
    sel.className = 'meq-select';
    options.forEach((opt, idx) => {
      const o = document.createElement('option');
      o.value = String(idx);
      o.textContent = opt;
      sel.appendChild(o);
    });
    sel.addEventListener('change', () => {
      if (selectedModIdx === null) return;
      engine.pushUndo?.();
      engine.setParam(mPid(selectedModIdx, k), parseInt(sel.value, 10));
      syncModsUi();
    });
    grp.append(sp, sel);
    modInspControls.appendChild(grp);
    return sel;
  };

  const selModTargetBand = makeModSelect('Target Band', ['Band 1', 'Band 2', 'Band 3', 'Band 4', 'Band 5', 'Band 6', 'Band 7'], 2);
  const selModTargetParam = makeModSelect('Param', MOD_TARGETS, 3);

  const makeModSlider = (label, min, max, step, k, fmt) => {
    const grp = document.createElement('div');
    grp.className = 'meq-ctrl-grp';
    const sp = document.createElement('span');
    sp.textContent = label;
    const inp = document.createElement('input');
    inp.type = 'range';
    inp.min = String(min);
    inp.max = String(max);
    inp.step = String(step);
    inp.style.width = '90px';
    const val = document.createElement('span');
    val.className = 'meq-param-val';
    val.style.minWidth = '54px';
    inp.addEventListener('pointerdown', () => engine.pushUndo?.());
    inp.addEventListener('input', () => {
      if (selectedModIdx === null) return;
      const v = parseFloat(inp.value);
      setEqParam(mPid(selectedModIdx, k), v);
      val.textContent = fmt(v);
    });
    grp.append(sp, inp, val);
    modInspControls.appendChild(grp);
    return { inp, val, fmt };
  };

  const modDepthCtrl = makeModSlider('Depth', -1, 1, 0.01, 5, (v) => `${(v * 100).toFixed(0)}%`);
  const modRateCtrl = makeModSlider('Rate', 0.05, 25, 0.05, 4, (v) => `${v.toFixed(2)} Hz`);
  const modPitchCtrl = makeModSlider('Pitch Shift', -24, 36, 1, 6, (v) => `${v >= 0 ? '+' : ''}${Math.round(v)} st`);

  const modTrackedPitchReadout = document.createElement('span');
  modTrackedPitchReadout.className = 'meq-ctrl-grp';
  modTrackedPitchReadout.style.color = '#7ab0cc';
  modTrackedPitchReadout.textContent = 'Tracked Pitch: -- Hz';
  modInspControls.appendChild(modTrackedPitchReadout);

  modInspector.append(modInspHeader, modInspControls);

  // --- Row 5: Collapsible BANDS 8x7 Matrix + Deep Band Inspector ---
  const bandsPanel = document.createElement('div');
  bandsPanel.className = 'meq-panel';
  root.appendChild(bandsPanel);

  const bandsHdr = document.createElement('div');
  bandsHdr.className = 'meq-panel-hdr';
  bandsPanel.appendChild(bandsHdr);

  const btnCollapseBands = document.createElement('button');
  btnCollapseBands.type = 'button';
  btnCollapseBands.className = 'meq-panel-title';
  btnCollapseBands.textContent = '▾ BANDS';

  const bandsHdrActions = document.createElement('div');
  bandsHdrActions.className = 'meq-utils-group';
  const btnBandsReset = document.createElement('button');
  btnBandsReset.type = 'button';
  btnBandsReset.className = 'meq-btn';
  btnBandsReset.textContent = 'Reset';
  btnBandsReset.addEventListener('click', () => {
    engine.pushUndo?.();
    engine.eqAction(ACT.resetBands);
    syncAll();
  });
  const btnBandsInvert = document.createElement('button');
  btnBandsInvert.type = 'button';
  btnBandsInvert.className = 'meq-btn';
  btnBandsInvert.textContent = 'Invert';
  btnBandsInvert.addEventListener('click', () => {
    engine.pushUndo?.();
    engine.eqAction(ACT.invertGains);
    syncAll();
  });
  const btnBandsSwap = document.createElement('button');
  btnBandsSwap.type = 'button';
  btnBandsSwap.className = 'meq-btn';
  btnBandsSwap.textContent = 'Swap gains';
  btnBandsSwap.addEventListener('click', () => {
    engine.pushUndo?.();
    engine.eqAction(ACT.swapGains);
    syncAll();
  });
  const btnBandGraphsMatrix = document.createElement('button');
  btnBandGraphsMatrix.type = 'button';
  btnBandGraphsMatrix.className = 'meq-btn';
  btnBandGraphsMatrix.textContent = 'Band graphs';
  bandsHdrActions.append(btnBandsReset, btnBandsInvert, btnBandsSwap, btnBandGraphsMatrix);
  bandsHdr.append(btnCollapseBands, bandsHdrActions);

  const bandsBody = document.createElement('div');
  bandsBody.className = 'meq-panel-body';
  bandsPanel.appendChild(bandsBody);

  btnCollapseBands.addEventListener('click', () => {
    bandsCollapsed = !bandsCollapsed;
    bandsBody.classList.toggle('collapsed', bandsCollapsed);
    btnCollapseBands.textContent = `${bandsCollapsed ? '▸' : '▾'} BANDS`;
  });

  // 8x7 Matrix Table
  const matrixScroll = document.createElement('div');
  matrixScroll.className = 'meq-matrix-scroll';
  const matrixTable = document.createElement('table');
  matrixTable.className = 'meq-matrix';
  matrixScroll.appendChild(matrixTable);
  bandsBody.appendChild(matrixScroll);

  const thead = document.createElement('thead');
  const headRow = document.createElement('tr');
  const cornerTh = document.createElement('th');
  cornerTh.className = 'meq-row-lbl';
  cornerTh.textContent = 'Parameter';
  headRow.appendChild(cornerTh);

  const bandHdrEls = [];
  const bandPwrEls = [];
  for (let b = 0; b < 7; b++) {
    const th = document.createElement('th');
    const hdr = document.createElement('div');
    hdr.className = 'meq-band-hdr';
    hdr.style.background = BAND_COLORS[b];
    const lbl = document.createElement('span');
    lbl.textContent = `Band ${b + 1}`;
    const pwr = document.createElement('button');
    pwr.type = 'button';
    pwr.className = 'meq-band-pwr';
    pwr.textContent = '●';
    pwr.title = `Enable / Disable Band ${b + 1}`;
    pwr.addEventListener('click', (e) => {
      e.stopPropagation();
      engine.pushUndo?.();
      const on = engine.getParam(bPid(b, 0)) >= 0.5;
      engine.setParam(bPid(b, 0), on ? 0 : 1);
      selectedBand = b;
      syncAll();
    });
    hdr.addEventListener('click', () => {
      selectedBand = b;
      syncAll();
    });
    markModDest(pwr, bPid(b, 0));
    hdr.append(lbl, pwr);
    th.appendChild(hdr);
    headRow.appendChild(th);
    bandHdrEls.push(hdr);
    bandPwrEls.push(pwr);
  }
  thead.appendChild(headRow);
  matrixTable.appendChild(thead);

  const tbody = document.createElement('tbody');
  matrixTable.appendChild(tbody);

  const matrixRowSpecs = [
    { label: 'Filter', type: 'select', k: 1 },
    { label: 'Frequency', type: 'bar', k: 2, min: 20, max: 20000, def: 1000, log: true, bipolar: false, fmt: fmtFreq },
    { label: 'Q', type: 'bar', k: 4, min: 0.1, max: 16.0, def: 1.0, log: true, bipolar: false, fmt: (v) => v.toFixed(2) },
    { label: 'Gain', type: 'bar', k: 3, min: -24, max: 24, def: 0, log: false, bipolar: true, fmt: fmtDb },
    { label: 'Dynamics', type: 'bar', k: 8, min: -24, max: 24, def: 0, log: false, bipolar: true, fmt: fmtDb },
    { label: 'Attack', type: 'bar', k: 11, min: 0, max: 500, def: 0, log: false, bipolar: false, fmt: fmtMs },
    { label: 'Release', type: 'bar', k: 12, min: 0, max: 2000, def: 0, log: false, bipolar: false, fmt: fmtMs },
    { label: 'Threshold', type: 'bar', k: 9, min: -60, max: 0, def: -24, log: false, bipolar: false, fmt: fmtThresh },
  ];

  const matrixCellUpdaters = [];
  matrixRowSpecs.forEach((spec) => {
    const tr = document.createElement('tr');
    const th = document.createElement('th');
    th.className = 'meq-row-lbl';
    th.textContent = spec.label;
    tr.appendChild(th);

    for (let b = 0; b < 7; b++) {
      const td = document.createElement('td');
      const pid = bPid(b, spec.k);
      if (spec.type === 'select') {
        const sel = document.createElement('select');
        sel.className = 'meq-mcell-select';
        FILTER_NAMES.forEach((fn, fi) => {
          const o = document.createElement('option');
          o.value = String(fi);
          o.textContent = fn;
          sel.appendChild(o);
        });
        sel.addEventListener('change', () => {
          engine.pushUndo?.();
          engine.setParam(pid, parseInt(sel.value, 10));
          selectedBand = b;
          syncAll();
        });
        td.appendChild(sel);
        matrixCellUpdaters.push(() => {
          const en = engine.getParam(bPid(b, 0)) >= 0.5;
          sel.value = String(Math.round(engine.getParam(pid)));
          sel.style.opacity = en ? '1' : '0.42';
        });
      } else {
        const box = document.createElement('div');
        box.className = 'meq-mcell-bar';
        const fill = document.createElement('div');
        fill.className = 'meq-mcell-fill';
        fill.style.background = BAND_COLORS[b];
        const txt = document.createElement('span');
        txt.className = 'meq-mcell-txt';
        box.append(fill, txt);
        td.appendChild(box);

        const valToNorm = (v) => {
          if (spec.log) {
            return (Math.log(Math.max(spec.min, v) / spec.min)) / Math.log(spec.max / spec.min);
          }
          return (v - spec.min) / (spec.max - spec.min);
        };
        const normToVal = (n) => {
          const c = Math.max(0, Math.min(1, n));
          if (spec.log) {
            return spec.min * Math.pow(spec.max / spec.min, c);
          }
          return spec.min + c * (spec.max - spec.min);
        };

        let dragging = false;
        let startX = 0;
        let startY = 0;
        let startNorm = 0;
        box.addEventListener('pointerdown', (e) => {
          e.preventDefault();
          box.setPointerCapture(e.pointerId);
          dragging = true;
          startX = e.clientX;
          startY = e.clientY;
          startNorm = valToNorm(engine.getParam(pid));
          selectedBand = b;
          engine.pushUndo?.();
          syncBandHeadersAndInspector();
        });
        box.addEventListener('pointermove', (e) => {
          if (!dragging) return;
          const delta = ((e.clientX - startX) - (e.clientY - startY)) / 140;
          const nextVal = normToVal(startNorm + delta);
          setEqParam(pid, nextVal);
          syncBandsMatrix();
          if (selectedBand === b) syncBandInspector();
          drawCanvas();
        });
        const stop = () => { dragging = false; };
        box.addEventListener('pointerup', stop);
        box.addEventListener('pointercancel', stop);
        box.addEventListener('dblclick', () => {
          engine.pushUndo?.();
          setEqParam(pid, spec.def);
          selectedBand = b;
          syncAll();
        });

        matrixCellUpdaters.push(() => {
          const v = engine.getParam(pid);
          const en = engine.getParam(bPid(b, 0)) >= 0.5;
          box.classList.toggle('dimmed', !en);
          const norm = Math.max(0, Math.min(1, valToNorm(v)));
          if (spec.bipolar) {
            const center = 50;
            const pos = norm * 100;
            fill.style.left = `${Math.min(center, pos)}%`;
            fill.style.width = `${Math.abs(pos - center)}%`;
          } else {
            fill.style.left = '0%';
            fill.style.width = `${norm * 100}%`;
          }
          txt.textContent = spec.fmt(v);
        });
      }
      tr.appendChild(td);
    }
    tbody.appendChild(tr);
  });

  // --- Deep Selected Band Inspector ---
  const inspector = document.createElement('div');
  inspector.className = 'meq-inspector';
  bandsBody.appendChild(inspector);

  const inspTop = document.createElement('div');
  inspTop.className = 'meq-insp-top';
  inspector.appendChild(inspTop);

  const inspBandTabs = document.createElement('div');
  inspBandTabs.className = 'meq-insp-tabs';
  const inspBandBtns = [];
  for (let b = 0; b < 7; b++) {
    const bb = document.createElement('button');
    bb.type = 'button';
    bb.className = 'meq-btn';
    bb.textContent = `${b + 1}`;
    bb.style.minWidth = '28px';
    bb.addEventListener('click', () => {
      selectedBand = b;
      syncAll();
    });
    inspBandTabs.appendChild(bb);
    inspBandBtns.push(bb);
  }
  const btnInspBandEnable = document.createElement('button');
  btnInspBandEnable.type = 'button';
  btnInspBandEnable.className = 'meq-btn';
  btnInspBandEnable.addEventListener('click', () => {
    engine.pushUndo?.();
    const on = engine.getParam(bPid(selectedBand, 0)) >= 0.5;
    engine.setParam(bPid(selectedBand, 0), on ? 0 : 1);
    syncAll();
  });
  markModDest(btnInspBandEnable, () => bPid(selectedBand, 0));
  inspBandTabs.appendChild(btnInspBandEnable);
  inspTop.appendChild(inspBandTabs);

  const inspSectionTabs = document.createElement('div');
  inspSectionTabs.className = 'meq-insp-tabs';
  const inspTabBtns = {};
  ['Filter', 'Dynamics', 'Harmonics'].forEach((tabName) => {
    const tb = document.createElement('button');
    tb.type = 'button';
    tb.className = 'meq-btn';
    tb.textContent = tabName;
    tb.addEventListener('click', () => {
      selectedInspectorTab = tabName;
      syncBandInspector();
    });
    inspSectionTabs.appendChild(tb);
    inspTabBtns[tabName] = tb;
  });
  inspTop.appendChild(inspSectionTabs);

  const inspContent = document.createElement('div');
  inspector.appendChild(inspContent);

  // Build Inspector helper widgets
  const makeInspBox = (parent, label) => {
    const box = document.createElement('div');
    box.className = 'meq-param-box';
    const head = document.createElement('div');
    head.className = 'meq-param-head';
    const lbl = document.createElement('span');
    lbl.textContent = label;
    const valEl = document.createElement('span');
    valEl.className = 'meq-param-val';
    head.append(lbl, valEl);
    box.appendChild(head);
    parent.appendChild(box);
    return { box, valEl };
  };

  // Tab 1: Filter
  const paneFilter = document.createElement('div');
  paneFilter.className = 'meq-insp-grid';
  const fTypeBox = makeInspBox(paneFilter, 'Filter Type');
  const selInspFilterType = document.createElement('select');
  selInspFilterType.className = 'meq-select';
  FILTER_NAMES.forEach((n, i) => {
    const o = document.createElement('option');
    o.value = String(i);
    o.textContent = n;
    selInspFilterType.appendChild(o);
  });
  selInspFilterType.addEventListener('change', () => {
    engine.pushUndo?.();
    engine.setParam(bPid(selectedBand, 1), parseInt(selInspFilterType.value, 10));
    syncAll();
  });
  fTypeBox.box.appendChild(selInspFilterType);

  const makeInspSlider = (parent, label, k, min, max, step, log, fmt, customPidFn) => {
    const { box, valEl } = makeInspBox(parent, label);
    const inp = document.createElement('input');
    inp.type = 'range';
    inp.className = 'meq-range';
    inp.min = log ? '0' : String(min);
    inp.max = log ? '1' : String(max);
    inp.step = log ? '0.001' : String(step);
    const getPid = () => (customPidFn ? customPidFn(selectedBand) : bPid(selectedBand, k));
    markModDest(box, getPid);
    inp.addEventListener('pointerdown', () => engine.pushUndo?.());
    inp.addEventListener('input', () => {
      const raw = parseFloat(inp.value);
      const val = log ? min * Math.pow(max / min, raw) : raw;
      setEqParam(getPid(), val);
      valEl.textContent = fmt(val);
      syncBandsMatrix();
      drawCanvas();
    });
    box.appendChild(inp);
    return () => {
      const v = engine.getParam(getPid());
      valEl.textContent = fmt(v);
      inp.value = log
        ? String(Math.max(0, Math.min(1, Math.log(Math.max(min, v) / min) / Math.log(max / min))))
        : String(v);
    };
  };

  const syncInspFreq = makeInspSlider(paneFilter, 'Frequency', 2, 20, 20000, 1, true, fmtFreq);
  const syncInspGain = makeInspSlider(paneFilter, 'Gain', 3, -24, 24, 0.1, false, fmtDb);
  const syncInspQ = makeInspSlider(paneFilter, 'Q', 4, 0.1, 16.0, 0.05, true, (v) => v.toFixed(2));

  const fSlopeBox = makeInspBox(paneFilter, 'Slope');
  const selInspSlope = document.createElement('select');
  selInspSlope.className = 'meq-select';
  BAND_SLOPES.forEach((dbOct, idx) => {
    const o = document.createElement('option');
    o.value = String(idx + 1);
    o.textContent = `${dbOct} dB/oct`;
    selInspSlope.appendChild(o);
  });
  selInspSlope.addEventListener('change', () => {
    engine.pushUndo?.();
    engine.setParam(bPid(selectedBand, 5), parseInt(selInspSlope.value, 10));
    drawCanvas();
  });
  fSlopeBox.box.appendChild(selInspSlope);

  const fChanBox = makeInspBox(paneFilter, 'Channel');
  const selInspChannel = document.createElement('select');
  selInspChannel.className = 'meq-select';
  selInspChannel.addEventListener('change', () => {
    engine.pushUndo?.();
    const idx = parseInt(selInspChannel.value, 10);
    if (BAND_CHANNELS_BASE.length >= 5) {
      // Map 5-option list ['L+R', 'L', 'R', 'M', 'S'] cleanly to DSP BandChannel (0,1,2) + ms_mode (409)
      if (idx === 3) {
        engine.setParam(PID.msMode, 1);
        engine.setParam(bPid(selectedBand, 6), 1);
      } else if (idx === 4) {
        engine.setParam(PID.msMode, 1);
        engine.setParam(bPid(selectedBand, 6), 2);
      } else {
        engine.setParam(bPid(selectedBand, 6), Math.min(2, idx));
      }
    } else {
      engine.setParam(bPid(selectedBand, 6), idx);
    }
    syncAll();
  });
  fChanBox.box.appendChild(selInspChannel);

  // Tab 2: Dynamics
  const paneDyn = document.createElement('div');
  paneDyn.className = 'meq-insp-grid';

  const dynTogBox = makeInspBox(paneDyn, 'Dynamics & Source');
  const dynTogRow = document.createElement('div');
  dynTogRow.style.display = 'flex';
  dynTogRow.style.flexWrap = 'wrap';
  dynTogRow.style.gap = '4px';
  const makeInspToggle = (parent, label, k, customPidFn) => {
    const b = document.createElement('button');
    b.type = 'button';
    b.className = 'meq-btn';
    b.textContent = label;
    const getPid = () => (customPidFn ? customPidFn(selectedBand) : bPid(selectedBand, k));
    markModDest(b, getPid);
    b.addEventListener('click', () => {
      engine.pushUndo?.();
      const on = engine.getParam(getPid()) >= 0.5;
      engine.setParam(getPid(), on ? 0 : 1);
      syncAll();
    });
    parent.appendChild(b);
    return () => {
      const on = engine.getParam(getPid()) >= 0.5;
      b.classList.toggle('active-green', on);
    };
  };
  const syncDynEn = makeInspToggle(dynTogRow, 'Dyn On', 7);
  const syncDynTap = makeInspToggle(dynTogRow, 'InputTap', 20);
  dynTogBox.box.appendChild(dynTogRow);

  // Sidechain: the detector of this band reads another source; LISTEN plays the filtered key
  const scBox = makeInspBox(paneDyn, 'Sidechain Key');
  const scRow = document.createElement('div');
  scRow.className = 'meq-sc-row';
  const selScSrc = document.createElement('select');
  selScSrc.className = 'meq-select meq-sc-src';
  selScSrc.setAttribute('aria-label', 'Band sidechain source');
  const scGroup = (title, items) => {
    const g = document.createElement('optgroup');
    g.label = title;
    items.forEach(([v, n]) => {
      const o = document.createElement('option');
      o.value = String(v);
      o.textContent = n;
      g.appendChild(o);
    });
    selScSrc.appendChild(g);
  };
  scGroup('AUDIO', SC_AUDIO_SOURCES.map(([v, n]) => [v, v === 0 ? 'Band input' : v === 1 ? 'FX rack out' : n]));
  scGroup('MOD', MOD_SOURCE_NAMES.map((n, i) => [32 + i, n]).filter((x, i) => i > 0 && i < 64 && x[1]));
  selScSrc.addEventListener('change', () => {
    engine.pushUndo?.();
    engine.setParam(SC_EQ_SRC + selectedBand, parseInt(selScSrc.value, 10));
    syncAll();
  });
  scRow.appendChild(selScSrc);
  const syncScListen = makeInspToggle(scRow, 'Listen', 0, (b) => SC_EQ_LISTEN + b);
  scBox.box.appendChild(scRow);
  const syncScKey = () => {
    const v = String(Math.round(engine.getParam(SC_EQ_SRC + selectedBand)));
    if (![...selScSrc.options].some((o) => o.value === v)) {
      const o = document.createElement('option');
      o.value = v;
      o.textContent = `#${v}`;
      selScSrc.appendChild(o);
    }
    selScSrc.value = v;
    scBox.valEl.textContent = v === '0' ? '' : 'ON';
    syncScListen();
  };

  const detModeBox = makeInspBox(paneDyn, 'Detector Mode');
  const selDetMode = document.createElement('select');
  selDetMode.className = 'meq-select';
  DETECTOR_MODES.forEach((n, i) => {
    const o = document.createElement('option');
    o.value = String(i);
    o.textContent = n;
    selDetMode.appendChild(o);
  });
  selDetMode.addEventListener('change', () => {
    engine.pushUndo?.();
    engine.setParam(bPid(selectedBand, 18), parseInt(selDetMode.value, 10));
  });
  detModeBox.box.appendChild(selDetMode);

  const shapeBox = makeInspBox(paneDyn, 'Transfer Shape');
  const selShape = document.createElement('select');
  selShape.className = 'meq-select';
  TRANSFER_SHAPES.forEach((n, i) => {
    const o = document.createElement('option');
    o.value = String(i);
    o.textContent = n;
    selShape.appendChild(o);
  });
  selShape.addEventListener('change', () => {
    engine.pushUndo?.();
    engine.setParam(bPid(selectedBand, 21), parseInt(selShape.value, 10));
  });
  shapeBox.box.appendChild(selShape);

  const syncDynGain = makeInspSlider(paneDyn, 'Dyn Gain', 8, -24, 24, 0.1, false, fmtDb);
  const syncDynThresh = makeInspSlider(paneDyn, 'Threshold', 9, -60, 0, 0.5, false, fmtThresh);
  const syncDynLvlGain = makeInspSlider(paneDyn, 'Level Gain', 10, -24, 24, 0.1, false, fmtDb);
  const syncDynAtk = makeInspSlider(paneDyn, 'Attack (0=Auto)', 11, 0, 500, 1, false, fmtMs);
  const syncDynRel = makeInspSlider(paneDyn, 'Release (0=Auto)', 12, 0, 2000, 5, false, fmtMs);
  const syncDynRms = makeInspSlider(paneDyn, 'RMS Length', 14, 0, 100, 1, false, (v) => (v <= 0.1 ? 'Peak' : `${v.toFixed(0)} ms`));
  const syncDynHold = makeInspSlider(paneDyn, 'Peak Hold', 15, 0, 200, 1, false, (v) => `${v.toFixed(0)} ms`);
  const syncDynDelay = makeInspSlider(paneDyn, 'Detector Delay', 16, 0, 50, 0.5, false, (v) => `${v.toFixed(1)} ms`);
  const syncDynTrans = makeInspSlider(paneDyn, 'Transient Mix', 13, 0, 1, 0.01, false, (v) => `${(v * 100).toFixed(0)}%`);
  const syncDynLink = makeInspSlider(paneDyn, 'Channel Link', 17, 0, 1, 0.01, false, (v) => `${(v * 100).toFixed(0)}%`);

  const bpBox = makeInspBox(paneDyn, 'BP Pre-Filter');
  const bpRow = document.createElement('div');
  bpRow.style.display = 'flex';
  bpRow.style.gap = '4px';
  const syncBpEn = makeInspToggle(bpRow, 'BP On', 22);
  const btnAutoOpto = document.createElement('button');
  btnAutoOpto.type = 'button';
  btnAutoOpto.className = 'meq-btn';
  btnAutoOpto.textContent = 'Auto-Opto';
  btnAutoOpto.title = 'Set Attack & Release to Auto Opto (0 ms)';
  btnAutoOpto.addEventListener('click', () => {
    engine.pushUndo?.();
    engine.setParam(bPid(selectedBand, 11), 0);
    engine.setParam(bPid(selectedBand, 12), 0);
    syncAll();
  });
  bpRow.appendChild(btnAutoOpto);
  bpBox.box.appendChild(bpRow);
  const syncBpFreq = makeInspSlider(paneDyn, 'BP Freq', 23, 20, 20000, 1, true, fmtFreq);
  const syncBpQ = makeInspSlider(paneDyn, 'BP Q', 24, 0.2, 16, 0.1, true, (v) => v.toFixed(2));

  const detMeterBox = makeInspBox(paneDyn, 'Detector Level');
  const detMeterWrap = document.createElement('div');
  detMeterWrap.className = 'meq-det-meter';
  const detMeterFill = document.createElement('div');
  detMeterFill.className = 'meq-det-meter-fill';
  detMeterWrap.appendChild(detMeterFill);
  detMeterBox.box.appendChild(detMeterWrap);

  // Tab 3: Harmonics
  const paneHarm = document.createElement('div');
  paneHarm.className = 'meq-insp-grid';
  const syncHarmDepth = makeInspSlider(paneHarm, 'Harmonics Depth', 25, -1, 1, 0.01, false, (v) => `${(v * 100).toFixed(0)}%`);
  const syncHarmSemi = makeInspSlider(paneHarm, 'Semitones', 27, 1, 24, 0.5, false, (v) => `${v.toFixed(1)} st`);
  const syncHarmCount = makeInspSlider(paneHarm, 'Harmonic Count', 28, 0, 6, 1, false, (v) => `${Math.round(v)}`);

  const harmModeBox = makeInspBox(paneHarm, 'Spacing & Coupling');
  const harmModeRow = document.createElement('div');
  harmModeRow.style.display = 'flex';
  harmModeRow.style.flexWrap = 'wrap';
  harmModeRow.style.gap = '4px';
  const btnHarmLin = document.createElement('button');
  btnHarmLin.type = 'button';
  btnHarmLin.className = 'meq-btn';
  btnHarmLin.addEventListener('click', () => {
    engine.pushUndo?.();
    const isLin = engine.getParam(bPid(selectedBand, 26)) >= 0.5;
    engine.setParam(bPid(selectedBand, 26), isLin ? 0 : 1);
    syncBandInspector();
    drawCanvas();
  });
  const syncHarmDynFund = makeInspToggle(harmModeRow, 'Dyn by Fund', 0, hFundPid);
  harmModeRow.appendChild(btnHarmLin);
  harmModeBox.box.appendChild(harmModeRow);

  const harmGridBox = makeInspBox(paneHarm, 'Harmonics Grid (H1–H6)');
  const harmGridWrap = document.createElement('div');
  harmGridWrap.className = 'meq-harm-grid';
  const harmBitBtns = [];
  for (let bit = 0; bit < 6; bit++) {
    const hb = document.createElement('button');
    hb.type = 'button';
    hb.className = 'meq-btn';
    hb.style.padding = '3px 6px';
    hb.textContent = `H${bit + 1}`;
    hb.addEventListener('click', () => {
      engine.pushUndo?.();
      const mask = Math.round(engine.getParam(bPid(selectedBand, 29))) & 0x3F;
      const next = mask ^ (1 << bit);
      engine.setParam(bPid(selectedBand, 29), next);
      syncBandInspector();
      drawCanvas();
    });
    harmGridWrap.appendChild(hb);
    harmBitBtns.push(hb);
  }
  harmGridBox.box.appendChild(harmGridWrap);

  inspContent.append(paneFilter, paneDyn, paneHarm);

  // --- Row 6: Collapsible AUTOMATIC EQUALIZER Bar ---
  const autoEqPanel = document.createElement('div');
  autoEqPanel.className = 'meq-panel';
  root.appendChild(autoEqPanel);

  const autoEqHdr = document.createElement('div');
  autoEqHdr.className = 'meq-panel-hdr';
  const btnCollapseAutoEq = document.createElement('button');
  btnCollapseAutoEq.type = 'button';
  btnCollapseAutoEq.className = 'meq-panel-title';
  btnCollapseAutoEq.textContent = '▾ AUTOMATIC EQUALIZER';
  const autoEqStatus = document.createElement('span');
  autoEqStatus.style.fontSize = '10px';
  autoEqStatus.style.color = '#8ea4b0';
  autoEqHdr.append(btnCollapseAutoEq, autoEqStatus);
  autoEqPanel.appendChild(autoEqHdr);

  const autoEqBody = document.createElement('div');
  autoEqBody.className = 'meq-autoeq-body';
  autoEqPanel.appendChild(autoEqBody);

  btnCollapseAutoEq.addEventListener('click', () => {
    autoEqCollapsed = !autoEqCollapsed;
    autoEqBody.classList.toggle('collapsed', autoEqCollapsed);
    btnCollapseAutoEq.textContent = `${autoEqCollapsed ? '▸' : '▾'} AUTOMATIC EQUALIZER`;
  });

  const autoRow1 = document.createElement('div');
  autoRow1.className = 'meq-autoeq-row';
  const autoRow2 = document.createElement('div');
  autoRow2.className = 'meq-autoeq-row';
  autoEqBody.append(autoRow1, autoRow2);

  const btnAnalyseRef = document.createElement('button');
  btnAnalyseRef.type = 'button';
  btnAnalyseRef.className = 'meq-btn';
  const refLed = document.createElement('span');
  refLed.className = 'meq-led';
  btnAnalyseRef.append(refLed, document.createTextNode('ANALYSE reference'));
  btnAnalyseRef.addEventListener('click', () => {
    engine.eqAction(ACT.toggleAnalyzeSource);
    syncAutoEqUi();
  });

  const selProfile = document.createElement('select');
  selProfile.className = 'meq-select';
  SOURCE_PROFILES.forEach((p, idx) => {
    const o = document.createElement('option');
    o.value = String(idx);
    o.textContent = p;
    selProfile.appendChild(o);
  });
  selProfile.addEventListener('change', () => {
    const idx = parseInt(selProfile.value, 10);
    engine.eqAction(ACT.profileBase + idx);
    uploadStatusText = `Profile: ${SOURCE_PROFILES[idx]}`;
    syncAll();
  });

  const lblLoadFile = document.createElement('label');
  lblLoadFile.className = 'meq-btn meq-file-lbl';
  lblLoadFile.textContent = 'Load Audio File...';
  const inpAudioFile = document.createElement('input');
  inpAudioFile.type = 'file';
  inpAudioFile.accept = 'audio/*';
  inpAudioFile.addEventListener('change', async () => {
    const file = inpAudioFile.files && inpAudioFile.files[0];
    if (!file) return;
    uploadStatusText = `Analyzing ${file.name}...`;
    syncAutoEqUi();
    try {
      const buf = await file.arrayBuffer();
      await engine.analyzeAudioFile(buf);
      uploadStatusText = `Loaded ref: ${file.name}`;
    } catch (err) {
      uploadStatusText = `File error: ${err && err.message ? err.message : 'decode failed'}`;
    }
    inpAudioFile.value = '';
    syncAll();
  });
  lblLoadFile.appendChild(inpAudioFile);

  const btnAnalyseInput = document.createElement('button');
  btnAnalyseInput.type = 'button';
  btnAnalyseInput.className = 'meq-btn';
  const inputLed = document.createElement('span');
  inputLed.className = 'meq-led';
  btnAnalyseInput.append(inputLed, document.createTextNode('ANALYSE input'));
  btnAnalyseInput.addEventListener('click', () => {
    engine.eqAction(ACT.toggleAnalyzeTarget);
    syncAutoEqUi();
  });

  const btnEqualize = document.createElement('button');
  btnEqualize.type = 'button';
  btnEqualize.className = 'meq-btn';
  btnEqualize.textContent = 'EQUALIZE';
  btnEqualize.addEventListener('click', () => {
    engine.pushUndo?.();
    engine.eqAction(ACT.equalize);
    syncAll();
  });

  const btnSeparate = document.createElement('button');
  btnSeparate.type = 'button';
  btnSeparate.className = 'meq-btn';
  btnSeparate.textContent = 'SEPARATE';
  btnSeparate.addEventListener('click', () => {
    engine.pushUndo?.();
    engine.eqAction(ACT.separate);
    syncAll();
  });

  autoRow1.append(btnAnalyseRef, selProfile, lblLoadFile, btnAnalyseInput, btnEqualize, btnSeparate);

  const btnAutoReset = document.createElement('button');
  btnAutoReset.type = 'button';
  btnAutoReset.className = 'meq-btn';
  btnAutoReset.textContent = 'Reset';
  btnAutoReset.addEventListener('click', () => {
    engine.eqAction(ACT.resetAnalysis);
    uploadStatusText = '';
    syncAll();
  });

  const btnRemoveRes = document.createElement('button');
  btnRemoveRes.type = 'button';
  btnRemoveRes.className = 'meq-btn';
  btnRemoveRes.textContent = 'Remove resonances';
  btnRemoveRes.addEventListener('click', () => {
    engine.pushUndo?.();
    engine.eqAction(ACT.removeResonances);
    syncAll();
  });

  const btnSwapRefInput = document.createElement('button');
  btnSwapRefInput.type = 'button';
  btnSwapRefInput.className = 'meq-btn';
  btnSwapRefInput.textContent = 'Swap ref/input';
  btnSwapRefInput.addEventListener('click', () => {
    engine.eqAction(ACT.swapSourceTarget);
    syncAll();
  });

  const maxBandsWrap = document.createElement('label');
  maxBandsWrap.className = 'meq-ctrl-grp';
  maxBandsWrap.innerHTML = '<span>Max bands</span>';
  const selMaxBands = document.createElement('select');
  selMaxBands.className = 'meq-select';
  for (let n = 1; n <= 7; n++) {
    const o = document.createElement('option');
    o.value = String(n);
    o.textContent = String(n);
    selMaxBands.appendChild(o);
  }
  selMaxBands.addEventListener('change', () => {
    engine.setParam(PID.maxBands, parseInt(selMaxBands.value, 10));
  });
  maxBandsWrap.appendChild(selMaxBands);

  autoRow2.append(btnAutoReset, btnRemoveRes, btnSwapRefInput, maxBandsWrap);

  // ---------------------------------------------------------------------------
  // 5. Button Event Wiring (Header, Edge HP/LP, Graph Toolbar)
  // ---------------------------------------------------------------------------
  btnBypass.addEventListener('click', () => {
    engine.pushUndo?.();
    const active = engine.getParam(PID.enabled) >= 0.5;
    engine.setParam(PID.enabled, active ? 0 : 1);
    syncAll();
  });
  btnAgc.addEventListener('click', () => {
    engine.pushUndo?.();
    engine.setParam(PID.agc, engine.getParam(PID.agc) >= 0.5 ? 0 : 1);
    syncTopButtons();
  });
  btnLimiter.addEventListener('click', () => {
    engine.pushUndo?.();
    engine.setParam(PID.safetyLimiter, engine.getParam(PID.safetyLimiter) >= 0.5 ? 0 : 1);
    syncTopButtons();
  });
  btnMs.addEventListener('click', () => {
    engine.pushUndo?.();
    engine.setParam(PID.msMode, engine.getParam(PID.msMode) >= 0.5 ? 0 : 1);
    syncAll();
  });

  const EQ_LOCK_IDS = (() => {
    const ids = [];
    for (let i = 400; i <= 422; i++) ids.push(i);
    for (let i = 500; i <= 716; i++) ids.push(i);
    for (let i = 720; i <= 751; i++) ids.push(i);
    return ids;
  })();

  btnLockTop.addEventListener('click', () => {
    if (typeof engine.toggleLock !== 'function') return;
    const currentlyLocked = engine.isLocked?.(PID.enabled) || false;
    suppressRefresh = true;
    try {
      for (let i = 0; i < EQ_LOCK_IDS.length; i++) {
        const id = EQ_LOCK_IDS[i];
        if ((engine.isLocked?.(id) || false) === currentlyLocked) {
          engine.toggleLock(id);
        }
      }
    } finally {
      suppressRefresh = false;
    }
    syncTopButtons();
  });

  btnHp.addEventListener('click', () => {
    engine.pushUndo?.();
    engine.setParam(PID.hpEnabled, engine.getParam(PID.hpEnabled) >= 0.5 ? 0 : 1);
    syncGraphToolbar();
    drawCanvas();
  });
  selHpSlope.addEventListener('change', () => {
    engine.pushUndo?.();
    engine.setParam(PID.hpSlope, parseInt(selHpSlope.value, 10));
    drawCanvas();
  });
  btnLp.addEventListener('click', () => {
    engine.pushUndo?.();
    engine.setParam(PID.lpEnabled, engine.getParam(PID.lpEnabled) >= 0.5 ? 0 : 1);
    syncGraphToolbar();
    drawCanvas();
  });
  selLpSlope.addEventListener('change', () => {
    engine.pushUndo?.();
    engine.setParam(PID.lpSlope, parseInt(selLpSlope.value, 10));
    drawCanvas();
  });

  const wireEdgeFreqDrag = (el, pid, minHz, maxHz) => {
    let drag = false;
    let startX = 0;
    let startFreq = minHz;
    el.addEventListener('pointerdown', (e) => {
      e.preventDefault();
      el.setPointerCapture(e.pointerId);
      drag = true;
      startX = e.clientX;
      startFreq = engine.getParam(pid);
      engine.pushUndo?.();
    });
    el.addEventListener('pointermove', (e) => {
      if (!drag) return;
      const ratio = Math.pow(2, (e.clientX - startX) / 48);
      const next = Math.max(minHz, Math.min(maxHz, startFreq * ratio));
      setEqParam(pid, next);
      syncGraphToolbar();
      drawCanvas();
    });
    const end = () => { drag = false; };
    el.addEventListener('pointerup', end);
    el.addEventListener('pointercancel', end);
  };
  wireEdgeFreqDrag(hpFreqLbl, PID.hpFreq, 16, 2000);
  wireEdgeFreqDrag(lpFreqLbl, PID.lpFreq, 200, 20000);
  for (const [mel, mid] of [[btnAgc, PID.agc], [btnLimiter, PID.safetyLimiter], [btnHp, PID.hpEnabled], [btnLp, PID.lpEnabled], [hpFreqLbl, PID.hpFreq], [lpFreqLbl, PID.lpFreq]]) {
    markModDest(mel, mid);
  }

  btnAutoListen.addEventListener('click', () => {
    autoListenArmed = !autoListenArmed;
    if (!autoListenArmed) {
      engine.setParam(PID.autoListenActive, 0);
    }
    syncGraphToolbar();
  });
  btnAnalyzer.addEventListener('click', () => {
    analyzerOn = !analyzerOn;
    syncGraphToolbar();
    drawCanvas();
  });
  btnFill.addEventListener('click', () => {
    fillOn = !fillOn;
    syncGraphToolbar();
    drawCanvas();
  });
  btnRainbow.addEventListener('click', () => {
    rainbowOn = !rainbowOn;
    syncGraphToolbar();
    drawCanvas();
  });
  btnSonogram.addEventListener('click', () => {
    sonogramOn = !sonogramOn;
    syncGraphToolbar();
    drawCanvas();
  });
  btnPause.addEventListener('click', () => {
    const paused = engine.getParam(PID.analyzerPaused) >= 0.5;
    engine.setParam(PID.analyzerPaused, paused ? 0 : 1);
    syncGraphToolbar();
  });
  const toggleBandGraphs = () => {
    bandGraphsOn = !bandGraphsOn;
    syncGraphToolbar();
    drawCanvas();
  };
  btnBandGraphsTop.addEventListener('click', toggleBandGraphs);
  btnBandGraphsMatrix.addEventListener('click', toggleBandGraphs);

  // Close Areas dropdown on outside click
  const onDocPointerDown = (e) => {
    if (!areasWrap.contains(e.target)) {
      areasMenu.classList.remove('open');
    }
  };
  if (typeof document !== 'undefined') {
    document.addEventListener('pointerdown', onDocPointerDown);
  }

  // ---------------------------------------------------------------------------
  // 6. Canvas Geometry & Interactive Band / Whisker / Q / HP / LP Manipulation
  // ---------------------------------------------------------------------------
  const PAD_L = 38;
  const PAD_R = 36;
  const PAD_T = 14;
  const PAD_B = 22;

  const freqToX = (hz) => plotRect.x + freqToNorm(Math.max(20, Math.min(20000, hz))) * plotRect.w;
  const xToFreq = (px) => normToFreq(Math.max(0, Math.min(1, (px - plotRect.x) / Math.max(1, plotRect.w))));
  const dbToY = (db) => {
    const clamped = Math.max(-24, Math.min(24, db));
    return plotRect.y + ((24 - clamped) / 48) * plotRect.h;
  };
  const yToDb = (py) => {
    const t = Math.max(0, Math.min(1, (py - plotRect.y) / Math.max(1, plotRect.h)));
    return 24 - t * 48;
  };
  const specDbToY = (db) => {
    const clamped = Math.max(-60, Math.min(0, db));
    return plotRect.y + ((0 - clamped) / 60) * plotRect.h;
  };

  const getBandGeometry = (b) => {
    const enabled = engine.getParam(bPid(b, 0)) >= 0.5;
    const freq = engine.getParam(bPid(b, 2));
    const gain = engine.getParam(bPid(b, 3));
    const q = engine.getParam(bPid(b, 4));
    const dynGain = engine.getParam(bPid(b, 8));
    const cx = freqToX(freq);
    const cy = enabled ? dbToY(gain) : dbToY(0);
    const tipDb = Math.max(-24, Math.min(24, gain + dynGain));
    const wy = dbToY(tipDb);
    // Horizontal Q handlebar distance inversely proportional to Q
    const qHalfSpan = Math.max(14, Math.min(54, 38 / Math.sqrt(Math.max(0.1, q))));
    return { enabled, freq, gain, q, dynGain, cx, cy, wy, qHalfSpan };
  };

  const engageAutoListen = (freq, q) => {
    if (!listenSnapshot) {
      listenSnapshot = { prevActive: engine.getParam(PID.autoListenActive) };
    }
    setEqParam(PID.autoListenFreq, Math.max(20, Math.min(20000, freq)));
    setEqParam(PID.autoListenQ, Math.max(0.5, Math.min(16.0, q)));
    setEqParam(PID.autoListenActive, 1);
  };

  const restoreAutoListen = () => {
    if (!listenSnapshot) return;
    setEqParam(PID.autoListenActive, listenSnapshot.prevActive >= 0.5 && !autoListenArmed ? 1 : 0);
    listenSnapshot = null;
    syncGraphToolbar();
  };

  if (typeof window !== 'undefined') {
    window.addEventListener('blur', restoreAutoListen);
  }

  const getCanvasLocalPos = (e) => {
    const r = canvas.getBoundingClientRect();
    const dpr = (typeof window !== 'undefined' && window.devicePixelRatio) || 1;
    const sx = r.width > 0 ? (canvas.width / dpr) / r.width : 1;
    const sy = r.height > 0 ? (canvas.height / dpr) / r.height : 1;
    return {
      px: (e.clientX - r.left) * sx,
      py: (e.clientY - r.top) * sy,
      isCoarse: e.pointerType === 'touch',
    };
  };

  const hitTest = (px, py, isCoarse) => {
    const nodeR = isCoarse ? 26 : 22; // >= 22px touch-friendly hit radius
    const handleR = isCoarse ? 18 : 14;

    // 1. Selected band's Q handlebars
    const sg = getBandGeometry(selectedBand);
    if (sg.enabled) {
      if (Math.hypot(px - (sg.cx - sg.qHalfSpan), py - sg.cy) <= handleR) {
        return { kind: 'qLeft', bandIdx: selectedBand };
      }
      if (Math.hypot(px - (sg.cx + sg.qHalfSpan), py - sg.cy) <= handleR) {
        return { kind: 'qRight', bandIdx: selectedBand };
      }
    }

    // 2. Vertical dynamic whisker cap handles (enabled bands)
    for (let pass = 0; pass < 2; pass++) {
      for (let b = 0; b < 7; b++) {
        if ((pass === 0) !== (b === selectedBand)) continue;
        const g = getBandGeometry(b);
        if (!g.enabled || Math.abs(g.dynGain) < 0.25) continue;
        if (Math.hypot(px - g.cx, py - g.wy) <= handleR) {
          return { kind: 'whisker', bandIdx: b };
        }
      }
    }

    // 3. Band main nodes (prioritize selected, then enabled, then disabled)
    const order = [selectedBand];
    for (let b = 0; b < 7; b++) {
      if (b !== selectedBand) order.push(b);
    }
    order.sort((a, b) => {
      if (a === selectedBand) return -1;
      if (b === selectedBand) return 1;
      const ae = engine.getParam(bPid(a, 0)) >= 0.5 ? 0 : 1;
      const be = engine.getParam(bPid(b, 0)) >= 0.5 ? 0 : 1;
      return ae - be;
    });
    let bestBand = null;
    let bestDist = nodeR;
    for (let i = 0; i < order.length; i++) {
      const b = order[i];
      const g = getBandGeometry(b);
      const d = Math.hypot(px - g.cx, py - g.cy);
      if (d <= bestDist) {
        bestDist = d;
        bestBand = b;
      }
    }
    if (bestBand !== null) {
      return { kind: 'band', bandIdx: bestBand };
    }

    // 4. Crimson [HP] and [LP] vertical cut lines
    const hpOn = engine.getParam(PID.hpEnabled) >= 0.5;
    const lpOn = engine.getParam(PID.lpEnabled) >= 0.5;
    const hpX = freqToX(engine.getParam(PID.hpFreq));
    const lpX = freqToX(engine.getParam(PID.lpFreq));
    if (hpOn && Math.abs(px - hpX) <= 16) return { kind: 'hp' };
    if (lpOn && Math.abs(px - lpX) <= 16) return { kind: 'lp' };
    if (!hpOn && Math.abs(px - hpX) <= 16 && py <= plotRect.y + 26) return { kind: 'hp' };
    if (!lpOn && Math.abs(px - lpX) <= 16 && py <= plotRect.y + 26) return { kind: 'lp' };

    return null;
  };

  canvas.addEventListener('pointerdown', (e) => {
    e.preventDefault();
    canvas.setPointerCapture(e.pointerId);
    const { px, py, isCoarse } = getCanvasLocalPos(e);
    const hit = hitTest(px, py, isCoarse);
    const now = performance.now();
    const tapKey = hit ? `${hit.kind}:${hit.bandIdx ?? ''}` : 'empty';
    const isDoubleTap = (now - lastTapTime < 340) && tapKey === lastTapKey;
    lastTapTime = now;
    lastTapKey = tapKey;

    if (isDoubleTap) {
      engine.pushUndo?.();
      if (hit && hit.kind === 'band') {
        const b = hit.bandIdx;
        const on = engine.getParam(bPid(b, 0)) >= 0.5;
        setEqParam(bPid(b, 0), on ? 0 : 1);
        selectedBand = b;
      } else if (hit && hit.kind === 'hp') {
        setEqParam(PID.hpEnabled, engine.getParam(PID.hpEnabled) >= 0.5 ? 0 : 1);
      } else if (hit && hit.kind === 'lp') {
        setEqParam(PID.lpEnabled, engine.getParam(PID.lpEnabled) >= 0.5 ? 0 : 1);
      } else if (!hit) {
        // Double-tap empty canvas -> enable nearest disabled band (or selected) at pointer
        let targetB = -1;
        for (let b = 0; b < 7; b++) {
          if (engine.getParam(bPid(b, 0)) < 0.5) {
            targetB = b;
            break;
          }
        }
        if (targetB < 0) targetB = selectedBand;
        setEqParam(bPid(targetB, 0), 1);
        setEqParam(bPid(targetB, 2), xToFreq(px));
        setEqParam(bPid(targetB, 3), yToDb(py));
        selectedBand = targetB;
      }
      dragState = null;
      syncAll();
      return;
    }

    if (!hit) {
      hoverInfo = { freq: xToFreq(px), db: yToDb(py), x: px, y: py };
      drawCanvas();
      return;
    }

    engine.pushUndo?.();
    if (hit.kind === 'hp') {
      dragState = { kind: 'hp', startX: px };
      setEqParam(PID.hpEnabled, 1);
      syncGraphToolbar();
      drawCanvas();
      return;
    }
    if (hit.kind === 'lp') {
      dragState = { kind: 'lp', startX: px };
      setEqParam(PID.lpEnabled, 1);
      syncGraphToolbar();
      drawCanvas();
      return;
    }

    const b = hit.bandIdx;
    selectedBand = b;
    if (engine.getParam(bPid(b, 0)) < 0.5) {
      setEqParam(bPid(b, 0), 1);
    }
    const g = getBandGeometry(b);
    dragState = {
      kind: hit.kind,
      bandIdx: b,
      startX: px,
      startY: py,
      startQ: g.q,
      startDyn: g.dynGain,
      shiftDyn: hit.kind === 'band' && e.shiftKey,
    };
    if (autoListenArmed || e.shiftKey) {
      engageAutoListen(g.freq, g.q);
    }
    syncAll();
  });

  canvas.addEventListener('pointermove', (e) => {
    const { px, py, isCoarse } = getCanvasLocalPos(e);
    if (!dragState) {
      const hit = hitTest(px, py, isCoarse);
      hoverInfo = {
        kind: hit ? hit.kind : 'empty',
        bandIdx: hit?.bandIdx,
        freq: xToFreq(px),
        db: yToDb(py),
        x: px,
        y: py,
      };
      canvas.style.cursor = hit
        ? (hit.kind === 'hp' || hit.kind === 'lp' || hit.kind === 'qLeft' || hit.kind === 'qRight' ? 'ew-resize' : hit.kind === 'whisker' ? 'ns-resize' : 'grab')
        : 'crosshair';
      updateHud();
      drawCanvas();
      return;
    }

    if (dragState.kind === 'hp') {
      const f = Math.max(16, Math.min(2000, xToFreq(px)));
      setEqParam(PID.hpFreq, f);
      syncGraphToolbar();
      updateHud();
      drawCanvas();
      return;
    }
    if (dragState.kind === 'lp') {
      const f = Math.max(200, Math.min(20000, xToFreq(px)));
      setEqParam(PID.lpFreq, f);
      syncGraphToolbar();
      updateHud();
      drawCanvas();
      return;
    }

    const b = dragState.bandIdx;
    if (dragState.kind === 'qLeft' || dragState.kind === 'qRight') {
      const cx = freqToX(engine.getParam(bPid(b, 2)));
      const dist = Math.max(8, dragState.kind === 'qLeft' ? cx - px : px - cx);
      const q = Math.max(0.1, Math.min(16.0, Math.pow(38 / dist, 2)));
      setEqParam(bPid(b, 4), q);
      if (listenSnapshot) engageAutoListen(engine.getParam(bPid(b, 2)), q);
    } else if (dragState.kind === 'whisker' || dragState.shiftDyn || e.shiftKey) {
      const gain = engine.getParam(bPid(b, 3));
      const targetDb = yToDb(py);
      const dyn = Math.max(-24, Math.min(24, targetDb - gain));
      setEqParam(bPid(b, 8), dyn);
      if (listenSnapshot) engageAutoListen(engine.getParam(bPid(b, 2)), engine.getParam(bPid(b, 4)));
    } else if (dragState.kind === 'band') {
      const freq = xToFreq(px);
      const gain = yToDb(py);
      setEqParam(bPid(b, 2), freq);
      setEqParam(bPid(b, 3), gain);
      if (autoListenArmed || e.shiftKey || listenSnapshot) {
        engageAutoListen(freq, engine.getParam(bPid(b, 4)));
      }
    }
    syncBandsMatrix();
    syncBandInspector();
    updateHud();
    drawCanvas();
  });

  const endCanvasPointer = () => {
    dragState = null;
    restoreAutoListen();
  };
  canvas.addEventListener('pointerup', endCanvasPointer);
  canvas.addEventListener('pointercancel', endCanvasPointer);
  canvas.addEventListener('lostpointercapture', endCanvasPointer);

  canvas.addEventListener('wheel', (e) => {
    const { px, py } = getCanvasLocalPos(e);
    const hit = hitTest(px, py, false);
    const b = hit && hit.bandIdx !== undefined ? hit.bandIdx : selectedBand;
    if (engine.getParam(bPid(b, 0)) < 0.5) return;
    e.preventDefault();
    selectedBand = b;
    const q = engine.getParam(bPid(b, 4));
    const factor = e.deltaY < 0 ? 1.12 : 1 / 1.12;
    engine.setParam(bPid(b, 4), Math.max(0.1, Math.min(16.0, q * factor)));
    syncBandsMatrix();
    syncBandInspector();
    updateHud();
    drawCanvas();
  }, { passive: false });

  // ---------------------------------------------------------------------------
  // 7. Canvas Rendering (Steel-Blue Grid, Sonogram, 28 Areas, FFT, Curves, Nodes)
  // ---------------------------------------------------------------------------
  const drawAreasOverlay = (ctx) => {
    if (activeAreaPreset === 'Empty') return;

    if (activeAreaPreset.startsWith('Keyboard')) {
      const isTop = activeAreaPreset.includes('(top)');
      const variant = activeAreaPreset.includes('2') ? 2 : activeAreaPreset.includes('3') ? 3 : 1;
      const stripH = variant === 1 ? 18 : variant === 2 ? 26 : 34;
      const ky = isTop ? plotRect.y : plotRect.y + plotRect.h - stripH;
      const blackNotes = new Set([1, 3, 6, 8, 10]);

      ctx.save();
      for (let midi = 21; midi <= 108; midi++) {
        const f0 = 440 * Math.pow(2, (midi - 0.5 - 69) / 12);
        const f1 = 440 * Math.pow(2, (midi + 0.5 - 69) / 12);
        if (f1 < 20 || f0 > 20000) continue;
        const x0 = freqToX(Math.max(20, f0));
        const x1 = freqToX(Math.min(20000, f1));
        const isBlack = blackNotes.has(midi % 12);
        ctx.fillStyle = isBlack ? 'rgba(20, 28, 34, 0.72)' : 'rgba(235, 243, 248, 0.52)';
        ctx.fillRect(x0, ky, Math.max(1, x1 - x0), isBlack ? stripH * 0.65 : stripH);
        ctx.strokeStyle = 'rgba(20, 34, 42, 0.45)';
        ctx.lineWidth = 0.7;
        ctx.strokeRect(x0, ky, Math.max(1, x1 - x0), stripH);
        if (midi % 12 === 0 && (x1 - x0) >= 6) {
          ctx.fillStyle = '#0e1820';
          ctx.font = 'bold 9px sans-serif';
          ctx.fillText(`C${Math.floor(midi / 12) - 1}`, x0 + 2, ky + stripH - 4);
        }
      }
      ctx.restore();
      return;
    }

    if (activeAreaPreset === 'Octaves') {
      ctx.save();
      let f = 27.5; // A0
      let idx = 0;
      while (f < 20000) {
        const next = f * 2;
        const x0 = freqToX(Math.max(20, f));
        const x1 = freqToX(Math.min(20000, next));
        ctx.fillStyle = idx % 2 === 0 ? 'rgba(49, 80, 111, 0.14)' : 'rgba(122, 176, 204, 0.12)';
        ctx.fillRect(x0, plotRect.y, x1 - x0, plotRect.h);
        ctx.fillStyle = 'rgba(16, 28, 36, 0.72)';
        ctx.font = 'bold 10px sans-serif';
        ctx.fillText(`Oct ${idx} (${Math.round(f)}Hz)`, x0 + 4, plotRect.y + 16);
        f = next;
        idx++;
      }
      ctx.restore();
      return;
    }

    const boxes = AREA_BOXES[activeAreaPreset];
    if (!boxes) return;
    ctx.save();
    boxes.forEach(([fMin, fMax, label, color], idx) => {
      const x0 = freqToX(fMin);
      const x1 = freqToX(fMax);
      const w = Math.max(2, x1 - x0);
      ctx.fillStyle = color;
      ctx.fillRect(x0, plotRect.y, w, plotRect.h);
      ctx.strokeStyle = 'rgba(255,255,255,0.22)';
      ctx.lineWidth = 1;
      ctx.strokeRect(x0, plotRect.y, w, plotRect.h);
      ctx.fillStyle = 'rgba(15, 24, 30, 0.86)';
      ctx.font = 'bold 10px sans-serif';
      const labelY = plotRect.y + 14 + (idx % 2) * 14;
      if (w > 26) {
        ctx.fillText(label, x0 + 4, labelY, w - 6);
      }
    });
    ctx.restore();
  };

  const pushSonogramColumn = (specBins) => {
    if (!sonoCtx || !sonoCanvas || !specBins) return;
    const w = sonoCanvas.width;
    const h = sonoCanvas.height;
    // Scroll left by 1 pixel
    sonoCtx.drawImage(sonoCanvas, 1, 0, w - 1, h, 0, 0, w - 1, h);
    // Draw newest column at x = w - 1
    for (let py = 0; py < h; py++) {
      const normX = 1 - py / (h - 1);
      const bin = Math.min(127, Math.max(0, Math.round(normX * 127)));
      const db = specBins[bin];
      const mag = Math.max(0, Math.min(1, (db + 68) / 62));
      let r = 20;
      let g = 42;
      let b = 60;
      let a = mag * 0.82;
      if (mag > 0.72) {
        r = 250; g = Math.round(215 - (mag - 0.72) * 200); b = 70;
      } else if (mag > 0.42) {
        const t = (mag - 0.42) / 0.3;
        r = Math.round(55 + t * 190); g = Math.round(145 + t * 65); b = Math.round(150 - t * 90);
      } else if (mag > 0.12) {
        const t = (mag - 0.12) / 0.3;
        r = Math.round(25 + t * 30); g = Math.round(65 + t * 80); b = Math.round(105 + t * 45);
      } else {
        a = 0;
      }
      sonoCtx.fillStyle = `rgba(${r},${g},${b},${a.toFixed(2)})`;
      sonoCtx.fillRect(w - 1, py, 1, 1);
    }
  };

  const drawCurve128 = (ctx, bins, strokeStyle, fillStyle, baseY, lineWidth) => {
    if (!bins || bins.length < 128) return;
    ctx.beginPath();
    for (let i = 0; i < 128; i++) {
      const x = plotRect.x + (i / 127) * plotRect.w;
      const y = dbToY(bins[i]);
      if (i === 0) ctx.moveTo(x, y);
      else ctx.lineTo(x, y);
    }
    if (fillStyle) {
      ctx.save();
      ctx.lineTo(plotRect.x + plotRect.w, baseY);
      ctx.lineTo(plotRect.x, baseY);
      ctx.closePath();
      ctx.fillStyle = fillStyle;
      ctx.fill();
      ctx.restore();
      ctx.beginPath();
      for (let i = 0; i < 128; i++) {
        const x = plotRect.x + (i / 127) * plotRect.w;
        const y = dbToY(bins[i]);
        if (i === 0) ctx.moveTo(x, y);
        else ctx.lineTo(x, y);
      }
    }
    if (strokeStyle) {
      ctx.strokeStyle = strokeStyle;
      ctx.lineWidth = lineWidth || 1.5;
      ctx.stroke();
    }
  };

  const drawCanvas = () => {
    if (!canvas.isConnected || canvas.offsetParent === null) return;
    const ctx = canvas.getContext('2d');
    if (!ctx) return;
    const dpr = (typeof window !== 'undefined' && window.devicePixelRatio) || 1;
    const cssW = canvas.width / dpr;
    const cssH = canvas.height / dpr;
    if (cssW < 20 || cssH < 20) return;

    plotRect = {
      x: PAD_L,
      y: PAD_T,
      w: Math.max(40, cssW - PAD_L - PAD_R),
      h: Math.max(40, cssH - PAD_T - PAD_B),
    };

    ctx.save();
    ctx.scale(dpr, dpr);

    // Outer ruler bezel
    ctx.fillStyle = '#1b2b34';
    ctx.fillRect(0, 0, cssW, cssH);

    // 1. Signature Melda Cool Steel-Blue EQ Canvas
    const bgGrad = ctx.createLinearGradient(0, plotRect.y, 0, plotRect.y + plotRect.h);
    bgGrad.addColorStop(0, '#8aa4b1');
    bgGrad.addColorStop(1, '#7a7d84');
    ctx.fillStyle = bgGrad;
    ctx.fillRect(plotRect.x, plotRect.y, plotRect.w, plotRect.h);

    ctx.save();
    ctx.beginPath();
    ctx.rect(plotRect.x, plotRect.y, plotRect.w, plotRect.h);
    ctx.clip();

    // 2. Sonogram Waterfall (if ON) — rotated/mapped so vertical axis matches freq or horizontal time
    if (sonogramOn && sonoCanvas) {
      ctx.save();
      ctx.translate(plotRect.x, plotRect.y + plotRect.h);
      ctx.rotate(-Math.PI / 2);
      ctx.drawImage(sonoCanvas, 0, 0, plotRect.h, plotRect.w);
      ctx.restore();
    }

    // 3. Areas Guides
    drawAreasOverlay(ctx);

    // 4. Grid Lines
    const dbTicks = [24, 18, 12, 6, 0, -6, -12, -18, -24];
    dbTicks.forEach((db) => {
      const y = dbToY(db);
      ctx.beginPath();
      ctx.moveTo(plotRect.x, y);
      ctx.lineTo(plotRect.x + plotRect.w, y);
      ctx.strokeStyle = db === 0 ? 'rgba(18, 28, 36, 0.65)' : 'rgba(22, 36, 46, 0.22)';
      ctx.lineWidth = db === 0 ? 1.4 : 1;
      ctx.stroke();
    });

    const freqTicks = [20, 30, 40, 50, 100, 200, 300, 500, 1000, 2000, 5000, 10000, 20000];
    freqTicks.forEach((hz) => {
      const x = freqToX(hz);
      ctx.beginPath();
      ctx.moveTo(x, plotRect.y);
      ctx.lineTo(x, plotRect.y + plotRect.h);
      ctx.strokeStyle = 'rgba(22, 36, 46, 0.22)';
      ctx.lineWidth = 1;
      ctx.stroke();
    });

    const tel = lastTelemetry || engine.getTelemetry?.();

    // 5. Live FFT Spectrum
    if (analyzerOn && tel && tel.length >= TELE.len) {
      ctx.beginPath();
      for (let i = 0; i < 128; i++) {
        const x = plotRect.x + (i / 127) * plotRect.w;
        const y = specDbToY(tel[TELE.spectrum + i]);
        if (i === 0) ctx.moveTo(x, y);
        else ctx.lineTo(x, y);
      }
      if (fillOn) {
        ctx.save();
        ctx.lineTo(plotRect.x + plotRect.w, plotRect.y + plotRect.h);
        ctx.lineTo(plotRect.x, plotRect.y + plotRect.h);
        ctx.closePath();
        if (rainbowOn) {
          const rb = ctx.createLinearGradient(plotRect.x, 0, plotRect.x + plotRect.w, 0);
          rb.addColorStop(0.0, 'rgba(205, 55, 55, 0.68)');
          rb.addColorStop(0.18, 'rgba(232, 138, 42, 0.68)');
          rb.addColorStop(0.36, 'rgba(224, 212, 48, 0.68)');
          rb.addColorStop(0.54, 'rgba(56, 186, 86, 0.68)');
          rb.addColorStop(0.72, 'rgba(42, 184, 206, 0.68)');
          rb.addColorStop(0.86, 'rgba(68, 114, 224, 0.68)');
          rb.addColorStop(1.0, 'rgba(154, 72, 216, 0.68)');
          ctx.fillStyle = rb;
        } else {
          const fb = ctx.createLinearGradient(0, plotRect.y, 0, plotRect.y + plotRect.h);
          fb.addColorStop(0, 'rgba(49, 80, 111, 0.84)');
          fb.addColorStop(1, 'rgba(49, 80, 111, 0.32)');
          ctx.fillStyle = fb;
        }
        ctx.fill();
        ctx.restore();
      }
      ctx.strokeStyle = rainbowOn ? 'rgba(255,255,255,0.65)' : '#1e354d';
      ctx.lineWidth = 1.3;
      ctx.stroke();
    }

    // 6. Auto-EQ Reference & Input
    if (tel && tel.length >= TELE.len) {
      if (tel[TELE.sourceHasData] >= 0.5) {
        ctx.beginPath();
        for (let i = 0; i < 128; i++) {
          const x = plotRect.x + (i / 127) * plotRect.w;
          const y = specDbToY(tel[TELE.autoSource + i]);
          if (i === 0) ctx.moveTo(x, y);
          else ctx.lineTo(x, y);
        }
        ctx.strokeStyle = '#c42b2b';
        ctx.lineWidth = 1.6;
        ctx.stroke();
      }
      if (tel[TELE.targetHasData] >= 0.5) {
        ctx.beginPath();
        for (let i = 0; i < 128; i++) {
          const x = plotRect.x + (i / 127) * plotRect.w;
          const y = specDbToY(tel[TELE.autoTarget + i]);
          if (i === 0) ctx.moveTo(x, y);
          else ctx.lineTo(x, y);
        }
        ctx.strokeStyle = '#15a846';
        ctx.lineWidth = 1.6;
        ctx.stroke();
      }
    }

    // 7. Per-Band Translucent Colored Curves (Band graphs)
    const eqEnabled = engine.getParam(PID.enabled) >= 0.5;
    if (bandGraphsOn && eqEnabled && typeof engine.getBandCurve === 'function') {
      const zeroY = dbToY(0);
      for (let b = 0; b < 7; b++) {
        if (engine.getParam(bPid(b, 0)) < 0.5) continue;
        const bCurve = engine.getBandCurve(b);
        if (!bCurve || bCurve.length < 128) continue;
        const col = BAND_COLORS[b];
        ctx.save();
        ctx.globalAlpha = b === selectedBand ? 0.28 : 0.18;
        drawCurve128(ctx, bCurve, null, col, zeroY, 1);
        ctx.globalAlpha = b === selectedBand ? 0.85 : 0.55;
        drawCurve128(ctx, bCurve, col, null, zeroY, b === selectedBand ? 1.5 : 1.0);
        ctx.restore();
      }
    }

    // 8. Shaded Dynamic EQ Ribbon + 9. Black Composite Static EQ Curve
    if (tel && tel.length >= TELE.len) {
      const staticSlice = tel.subarray(TELE.eqStatic, TELE.eqStatic + 128);
      const dynSlice = tel.subarray(TELE.eqDynamic, TELE.eqDynamic + 128);

      ctx.save();
      ctx.globalAlpha = eqEnabled ? 1.0 : 0.35;
      // Ribbon between static & dynamic curves
      ctx.beginPath();
      for (let i = 0; i < 128; i++) {
        const x = plotRect.x + (i / 127) * plotRect.w;
        const y = dbToY(staticSlice[i]);
        if (i === 0) ctx.moveTo(x, y);
        else ctx.lineTo(x, y);
      }
      for (let i = 127; i >= 0; i--) {
        const x = plotRect.x + (i / 127) * plotRect.w;
        const y = dbToY(dynSlice[i]);
        ctx.lineTo(x, y);
      }
      ctx.closePath();
      ctx.fillStyle = 'rgba(21, 38, 46, 0.32)';
      ctx.fill();

      // Dynamic EQ outline
      drawCurve128(ctx, dynSlice, 'rgba(18, 30, 38, 0.72)', null, dbToY(0), 1.4);
      // Composite Static EQ Curve
      drawCurve128(ctx, staticSlice, '#10151a', null, dbToY(0), 2.3);
      // Right / side curves once a band works on one channel only
      let splitChannels = false;
      for (let b = 0; b < 7; b++) {
        if (engine.getParam(bPid(b, 0)) >= 0.5 && engine.getParam(bPid(b, 6)) >= 0.5) splitChannels = true;
      }
      const rs = splitChannels && typeof engine.getRsCurve === 'function' ? engine.getRsCurve() : null;
      if (rs && rs.length >= 256) {
        ctx.setLineDash([5, 3]);
        drawCurve128(ctx, rs.subarray(128, 256), 'rgba(32, 84, 128, 0.6)', null, dbToY(0), 1.2);
        drawCurve128(ctx, rs.subarray(0, 128), '#205480', null, dbToY(0), 2.0);
        ctx.setLineDash([]);
      }
      ctx.restore();
    }

    // 10. Crimson [HP] & [LP] Vertical Cut Lines
    const drawEdgeLine = (enabled, freq, tag) => {
      const x = freqToX(freq);
      ctx.save();
      ctx.strokeStyle = enabled ? '#98373e' : 'rgba(152, 55, 62, 0.42)';
      ctx.lineWidth = enabled ? 2 : 1.2;
      if (!enabled) ctx.setLineDash([4, 4]);
      ctx.beginPath();
      ctx.moveTo(x, plotRect.y);
      ctx.lineTo(x, plotRect.y + plotRect.h);
      ctx.stroke();
      ctx.setLineDash([]);
      const bw = 26;
      const bh = 15;
      const bx = Math.max(plotRect.x + 2, Math.min(plotRect.x + plotRect.w - bw - 2, x - bw / 2));
      ctx.fillStyle = enabled ? '#98373e' : 'rgba(152, 55, 62, 0.5)';
      ctx.fillRect(bx, plotRect.y + 3, bw, bh);
      ctx.fillStyle = '#ffffff';
      ctx.font = 'bold 9px sans-serif';
      ctx.textAlign = 'center';
      ctx.textBaseline = 'middle';
      ctx.fillText(tag, bx + bw / 2, plotRect.y + 3 + bh / 2);
      ctx.restore();
    };
    drawEdgeLine(engine.getParam(PID.hpEnabled) >= 0.5, engine.getParam(PID.hpFreq), 'HP');
    drawEdgeLine(engine.getParam(PID.lpEnabled) >= 0.5, engine.getParam(PID.lpFreq), 'LP');

    // 11. 7 Draggable Band Nodes + Whiskers + Q Handlebars + Live Dynamic Dots + Pitch Tracking
    for (let b = 0; b < 7; b++) {
      const g = getBandGeometry(b);
      const col = BAND_COLORS[b];
      const isSel = b === selectedBand;

      if (!g.enabled) {
        ctx.save();
        ctx.globalAlpha = isSel ? 0.8 : 0.45;
        ctx.beginPath();
        ctx.arc(g.cx, g.cy, 8, 0, Math.PI * 2);
        ctx.fillStyle = 'rgba(20, 32, 40, 0.55)';
        ctx.fill();
        ctx.strokeStyle = col;
        ctx.lineWidth = 1.6;
        ctx.setLineDash([2, 2]);
        ctx.stroke();
        ctx.setLineDash([]);
        ctx.fillStyle = '#e5eff5';
        ctx.font = 'bold 9px sans-serif';
        ctx.textAlign = 'center';
        ctx.textBaseline = 'middle';
        ctx.fillText(String(b + 1), g.cx, g.cy);
        ctx.restore();
        continue;
      }

      // Pitch-tracked effective frequency tether
      if (tel && tel.length >= TELE.len) {
        const effFreq = tel[TELE.bandEffFreq + b];
        if (effFreq >= 20 && Math.abs(effFreq - g.freq) > 1.5) {
          const ex = freqToX(effFreq);
          ctx.save();
          ctx.strokeStyle = col;
          ctx.lineWidth = 1.4;
          ctx.setLineDash([3, 3]);
          ctx.beginPath();
          ctx.moveTo(g.cx, g.cy);
          ctx.lineTo(ex, g.cy);
          ctx.stroke();
          ctx.setLineDash([]);
          ctx.beginPath();
          ctx.arc(ex, g.cy, 6, 0, Math.PI * 2);
          ctx.stroke();
          ctx.restore();
        }
      }

      // Vertical dynamic whisker + draggable cap
      if (Math.abs(g.dynGain) >= 0.15) {
        ctx.save();
        ctx.strokeStyle = col;
        ctx.lineWidth = 2.2;
        ctx.beginPath();
        ctx.moveTo(g.cx, g.cy);
        ctx.lineTo(g.cx, g.wy);
        ctx.stroke();

        // Whisker tip diamond handle
        ctx.fillStyle = '#ffffff';
        ctx.strokeStyle = col;
        ctx.lineWidth = 1.6;
        ctx.beginPath();
        ctx.moveTo(g.cx, g.wy - 5);
        ctx.lineTo(g.cx + 5, g.wy);
        ctx.lineTo(g.cx, g.wy + 5);
        ctx.lineTo(g.cx - 5, g.wy);
        ctx.closePath();
        ctx.fill();
        ctx.stroke();
        ctx.restore();
      }

      // Real-time dynamic movement dot
      if (tel && tel.length >= TELE.len) {
        const liveDyn = tel[TELE.bandDynGain + b];
        if (Math.abs(liveDyn) >= 0.08) {
          const ly = dbToY(Math.max(-24, Math.min(24, g.gain + liveDyn)));
          ctx.save();
          ctx.fillStyle = '#ffffff';
          ctx.shadowColor = col;
          ctx.shadowBlur = 7;
          ctx.beginPath();
          ctx.arc(g.cx, ly, 4.2, 0, Math.PI * 2);
          ctx.fill();
          ctx.restore();
        }
      }

      // Horizontal Q handlebars on selected band
      if (isSel) {
        ctx.save();
        ctx.strokeStyle = 'rgba(255,255,255,0.82)';
        ctx.lineWidth = 1.4;
        ctx.beginPath();
        ctx.moveTo(g.cx - g.qHalfSpan, g.cy);
        ctx.lineTo(g.cx + g.qHalfSpan, g.cy);
        ctx.stroke();
        [g.cx - g.qHalfSpan, g.cx + g.qHalfSpan].forEach((qx) => {
          ctx.fillStyle = '#ffffff';
          ctx.strokeStyle = '#15262e';
          ctx.lineWidth = 1.2;
          ctx.beginPath();
          ctx.arc(qx, g.cy, 4.2, 0, Math.PI * 2);
          ctx.fill();
          ctx.stroke();
        });
        ctx.restore();
      }

      // Numbered colored band node
      ctx.save();
      ctx.beginPath();
      ctx.arc(g.cx, g.cy, isSel ? 11 : 9.5, 0, Math.PI * 2);
      ctx.fillStyle = col;
      ctx.fill();
      ctx.lineWidth = isSel ? 2.4 : 1.5;
      ctx.strokeStyle = isSel ? '#ffffff' : '#11191f';
      ctx.stroke();
      ctx.fillStyle = '#ffffff';
      ctx.font = 'bold 10px sans-serif';
      ctx.textAlign = 'center';
      ctx.textBaseline = 'middle';
      ctx.fillText(String(b + 1), g.cx, g.cy + 0.5);
      ctx.restore();
    }

    ctx.restore(); // end plotRect clip

    // Axis Labels (outside plotRect)
    ctx.fillStyle = '#b4c7d1';
    ctx.font = '10px sans-serif';
    ctx.textAlign = 'right';
    ctx.textBaseline = 'middle';
    [24, 18, 12, 6, 0, -6, -12, -18, -24].forEach((db) => {
      ctx.fillText(`${db > 0 ? '+' : ''}${db}`, plotRect.x - 4, dbToY(db));
    });

    ctx.textAlign = 'left';
    [0, -10, -20, -30, -40, -50, -60].forEach((db) => {
      ctx.fillText(String(db), plotRect.x + plotRect.w + 4, specDbToY(db));
    });

    ctx.textAlign = 'center';
    ctx.textBaseline = 'top';
    [20, 50, 100, 200, 500, 1000, 2000, 5000, 10000, 20000].forEach((hz) => {
      const lbl = hz >= 1000 ? `${hz / 1000}k` : String(hz);
      ctx.fillText(lbl, freqToX(hz), plotRect.y + plotRect.h + 5);
    });

    ctx.restore();
  };

  const updateHud = () => {
    const b = dragState && dragState.bandIdx !== undefined ? dragState.bandIdx : selectedBand;
    const freq = engine.getParam(bPid(b, 2));
    const gain = engine.getParam(bPid(b, 3));
    const q = engine.getParam(bPid(b, 4));
    const dyn = engine.getParam(bPid(b, 8));
    let txt = `Band ${b + 1}: ${fmtFreq(freq)} (${noteName(freq)}) | ${fmtDb(gain)} | Q ${q.toFixed(2)} | Dyn ${fmtDb(dyn)}`;
    if (hoverInfo && !dragState) {
      txt += `   ·   Cursor: ${fmtFreq(hoverInfo.freq)} (${noteName(hoverInfo.freq)}) ${fmtDb(hoverInfo.db)}`;
    }
    hud.textContent = txt;
  };

  // ---------------------------------------------------------------------------
  // 8. Sync Functions
  // ---------------------------------------------------------------------------
  const syncTopButtons = () => {
    const eqOn = engine.getParam(PID.enabled) >= 0.5;
    btnBypass.textContent = eqOn ? 'ACTIVE' : 'BYPASS';
    btnBypass.classList.toggle('active-green', eqOn);
    btnBypass.classList.toggle('active-red', !eqOn);

    btnAgc.classList.toggle('active-green', engine.getParam(PID.agc) >= 0.5);
    btnLimiter.classList.toggle('active-green', engine.getParam(PID.safetyLimiter) >= 0.5);
    btnMs.classList.toggle('active-sky', engine.getParam(PID.msMode) >= 0.5);

    const activeSlot = engine.getActiveSlot ? engine.getActiveSlot() : 0;
    slotBtns.forEach((sb, idx) => sb.classList.toggle('active', idx === activeSlot));

    const locked = engine.isLocked ? engine.isLocked(PID.enabled) : false;
    btnLockTop.classList.toggle('active-red', locked);
    btnLockTop.textContent = locked ? 'Locked' : 'Lock';
  };

  const syncGlobalKnobsAndBars = () => {
    knobDryWet.setValue?.(engine.getParam(PID.dryWet));
    knobShift.setValue?.(engine.getParam(PID.shiftSt));
    knobInput.setValue?.(engine.getParam(PID.inputGain));
    knobOutput.setValue?.(engine.getParam(PID.outputGain));
    knobSaturation.setValue?.(engine.getParam(PID.softSat));
    knobAnalog.setValue?.(engine.getParam(PID.analog));
    barSmoothness.sync();
    barNonlinear.sync();
  };

  const syncAreasUi = () => {
    btnAreas.textContent = `Areas: ${activeAreaPreset}`;
    btnAreas.classList.toggle('active-sky', activeAreaPreset !== 'Empty');
    areaButtons.forEach((btn, idx) => {
      btn.classList.toggle('active', AREA_PRESETS[idx] === activeAreaPreset);
    });
  };

  const syncGraphToolbar = () => {
    const hpOn = engine.getParam(PID.hpEnabled) >= 0.5;
    const lpOn = engine.getParam(PID.lpEnabled) >= 0.5;
    btnHp.classList.toggle('active-green', hpOn);
    btnLp.classList.toggle('active-green', lpOn);
    hpFreqLbl.textContent = fmtFreq(engine.getParam(PID.hpFreq));
    lpFreqLbl.textContent = fmtFreq(engine.getParam(PID.lpFreq));

    const hpSlopeVal = Math.round(engine.getParam(PID.hpSlope));
    const lpSlopeVal = Math.round(engine.getParam(PID.lpSlope));
    selHpSlope.value = String(EDGE_SLOPES.reduce((a, c) => (Math.abs(c - hpSlopeVal) < Math.abs(a - hpSlopeVal) ? c : a), 12));
    selLpSlope.value = String(EDGE_SLOPES.reduce((a, c) => (Math.abs(c - lpSlopeVal) < Math.abs(a - lpSlopeVal) ? c : a), 12));

    btnAutoListen.classList.toggle('active-amber', autoListenArmed || engine.getParam(PID.autoListenActive) >= 0.5);
    btnAnalyzer.classList.toggle('active-sky', analyzerOn);
    btnFill.classList.toggle('active-sky', fillOn);
    btnRainbow.classList.toggle('active-sky', rainbowOn);
    btnSonogram.classList.toggle('active-sky', sonogramOn);
    btnPause.classList.toggle('active-amber', engine.getParam(PID.analyzerPaused) >= 0.5);
    btnBandGraphsTop.classList.toggle('active-green', bandGraphsOn);
    btnBandGraphsMatrix.classList.toggle('active-green', bandGraphsOn);
    syncAreasUi();
  };

  const syncBandHeadersAndInspector = () => {
    for (let b = 0; b < 7; b++) {
      const en = engine.getParam(bPid(b, 0)) >= 0.5;
      bandHdrEls[b].classList.toggle('disabled', !en);
      bandHdrEls[b].classList.toggle('selected', b === selectedBand);
      bandPwrEls[b].classList.toggle('on', en);
      inspBandBtns[b].style.background = b === selectedBand ? BAND_COLORS[b] : '';
      inspBandBtns[b].style.color = b === selectedBand ? '#ffffff' : '';
      inspBandBtns[b].classList.toggle('dimmed', !en && b !== selectedBand);
    }
    if (phoneSyncHook) phoneSyncHook();
  };

  const syncBandsMatrix = () => {
    syncBandHeadersAndInspector();
    for (let i = 0; i < matrixCellUpdaters.length; i++) {
      matrixCellUpdaters[i]();
    }
  };

  const syncBandInspector = () => {
    syncBandHeadersAndInspector();
    const en = engine.getParam(bPid(selectedBand, 0)) >= 0.5;
    btnInspBandEnable.textContent = en ? `Band ${selectedBand + 1}: ON` : `Band ${selectedBand + 1}: OFF`;
    btnInspBandEnable.classList.toggle('active-green', en);

    Object.entries(inspTabBtns).forEach(([name, btn]) => {
      btn.classList.toggle('active-sky', name === selectedInspectorTab);
    });
    paneFilter.style.display = phoneMode || selectedInspectorTab === 'Filter' ? 'grid' : 'none';
    paneDyn.style.display = phoneMode || selectedInspectorTab === 'Dynamics' ? 'grid' : 'none';
    paneHarm.style.display = phoneMode || selectedInspectorTab === 'Harmonics' ? 'grid' : 'none';

    // Filter pane
    selInspFilterType.value = String(Math.round(engine.getParam(bPid(selectedBand, 1))));
    syncInspFreq();
    syncInspGain();
    syncInspQ();
    selInspSlope.value = String(Math.max(1, Math.min(5, Math.round(engine.getParam(bPid(selectedBand, 5))))));

    // Channel selector labels adapt to M/S mode
    const msActive = engine.getParam(PID.msMode) >= 0.5;
    const chVal = Math.round(engine.getParam(bPid(selectedBand, 6)));
    if (lastMsModeForChannel !== msActive) {
      lastMsModeForChannel = msActive;
      selInspChannel.innerHTML = '';
      if (BAND_CHANNELS_BASE.length >= 5) {
        BAND_CHANNELS_BASE.forEach((lbl, idx) => {
          const o = document.createElement('option');
          o.value = String(idx);
          o.textContent = lbl;
          selInspChannel.appendChild(o);
        });
      } else {
        const labels = msActive ? ['M+S (Both)', 'Mid', 'Side'] : ['L+R (Both)', 'Left', 'Right'];
        labels.forEach((lbl, idx) => {
          const o = document.createElement('option');
          o.value = String(idx);
          o.textContent = lbl;
          selInspChannel.appendChild(o);
        });
      }
    }
    if (BAND_CHANNELS_BASE.length >= 5) {
      selInspChannel.value = msActive && chVal > 0 ? String(chVal + 2) : String(Math.min(2, chVal));
    } else {
      selInspChannel.value = String(Math.min(2, chVal));
    }

    // Dynamics pane
    syncDynEn();
    syncDynTap();
    syncScKey();
    selDetMode.value = String(Math.round(engine.getParam(bPid(selectedBand, 18))));
    selShape.value = String(Math.round(engine.getParam(bPid(selectedBand, 21))));
    syncDynGain();
    syncDynThresh();
    syncDynLvlGain();
    syncDynAtk();
    syncDynRel();
    syncDynRms();
    syncDynHold();
    syncDynDelay();
    syncDynTrans();
    syncDynLink();
    syncBpEn();
    syncBpFreq();
    syncBpQ();

    // Harmonics pane
    syncHarmDepth();
    syncHarmSemi();
    syncHarmCount();
    const isLin = engine.getParam(bPid(selectedBand, 26)) >= 0.5;
    btnHarmLin.textContent = isLin ? 'Linear (2f,3f..)' : 'Log (Semitones)';
    btnHarmLin.classList.toggle('active-sky', isLin);
    syncHarmDynFund();
    const gridMask = Math.round(engine.getParam(bPid(selectedBand, 29))) & 0x3F;
    harmBitBtns.forEach((hb, bit) => {
      hb.classList.toggle('active-green', (gridMask & (1 << bit)) !== 0);
    });
  };

  const syncModsUi = () => {
    for (let m = 0; m < 4; m++) {
      const en = engine.getParam(mPid(m, 0)) >= 0.5;
      const mode = Math.round(engine.getParam(mPid(m, 1)));
      modLedEls[m].classList.toggle('on', en && mode > 0);
      modBtnEls[m].classList.toggle('selected', selectedModIdx === m);
    }
    const open = selectedModIdx !== null;
    modInspector.classList.toggle('open', open);
    if (!open) return;

    const m = selectedModIdx;
    modInspTitle.textContent = `MODULATOR ${m + 1}`;
    const en = engine.getParam(mPid(m, 0)) >= 0.5;
    btnModEnable.textContent = en ? 'Enabled' : 'Disabled';
    btnModEnable.classList.toggle('active-green', en);
    btnModEnable.onclick = () => {
      engine.pushUndo?.();
      engine.setParam(mPid(m, 0), engine.getParam(mPid(m, 0)) >= 0.5 ? 0 : 1);
      syncModsUi();
    };
    const mode = Math.round(engine.getParam(mPid(m, 1)));
    modModeBtns.forEach((b, idx) => b.classList.toggle('active-green', idx === mode));
    selModTargetBand.value = String(Math.round(engine.getParam(mPid(m, 2))));
    selModTargetParam.value = String(Math.round(engine.getParam(mPid(m, 3))));

    const dVal = engine.getParam(mPid(m, 5));
    modDepthCtrl.inp.value = String(dVal);
    modDepthCtrl.val.textContent = modDepthCtrl.fmt(dVal);

    const rVal = engine.getParam(mPid(m, 4));
    modRateCtrl.inp.value = String(rVal);
    modRateCtrl.val.textContent = modRateCtrl.fmt(rVal);

    const pVal = engine.getParam(mPid(m, 6));
    modPitchCtrl.inp.value = String(pVal);
    modPitchCtrl.val.textContent = modPitchCtrl.fmt(pVal);
  };

  const syncAutoEqUi = () => {
    const tel = lastTelemetry || engine.getTelemetry?.();
    const maxB = Math.max(1, Math.min(7, Math.round(engine.getParam(PID.maxBands))));
    selMaxBands.value = String(maxB);

    if (tel && tel.length >= TELE.len) {
      const anSrc = tel[TELE.analyzingSource] >= 0.5;
      const anTgt = tel[TELE.analyzingTarget] >= 0.5;
      const hasSrc = tel[TELE.sourceHasData] >= 0.5;
      const hasTgt = tel[TELE.targetHasData] >= 0.5;
      const ready = hasSrc && hasTgt;

      refLed.classList.toggle('rec-red', anSrc);
      btnAnalyseRef.classList.toggle('active-red', anSrc);
      inputLed.classList.toggle('rec-green', anTgt);
      btnAnalyseInput.classList.toggle('active-green', anTgt);

      btnEqualize.classList.toggle('dimmed', !ready);
      btnSeparate.classList.toggle('dimmed', !ready);
      btnEqualize.classList.toggle('active-sky', ready);

      const statusParts = [];
      if (hasSrc) statusParts.push('Ref Ready');
      if (hasTgt) statusParts.push('Input Ready');
      if (uploadStatusText) statusParts.push(uploadStatusText);
      autoEqStatus.textContent = statusParts.join(' · ');
    }
  };

  const syncAll = () => {
    syncTopButtons();
    syncGlobalKnobsAndBars();
    syncGraphToolbar();
    syncBandsMatrix();
    syncBandInspector();
    syncModsUi();
    syncAutoEqUi();
    updateHud();
    drawCanvas();
    if (phoneSyncHook) phoneSyncHook(true);
  };

  // ---------------------------------------------------------------------------
  // 9. Resize & Frame Rendering
  // ---------------------------------------------------------------------------
  const resize = () => {
    const rect = canvasWrap.getBoundingClientRect();
    const dpr = (typeof window !== 'undefined' && window.devicePixelRatio) || 1;
    const w = Math.max(200, Math.floor(rect.width));
    const h = Math.max(180, Math.floor(rect.height));
    if (canvas.width !== Math.floor(w * dpr) || canvas.height !== Math.floor(h * dpr)) {
      canvas.width = Math.floor(w * dpr);
      canvas.height = Math.floor(h * dpr);
    }
    drawCanvas();
  };

  let resizeObserver = null;
  if (typeof ResizeObserver !== 'undefined') {
    resizeObserver = new ResizeObserver(() => resize());
    resizeObserver.observe(canvasWrap);
  }

  const renderFrame = (telemetry) => {
    const tel = telemetry || engine.getTelemetry?.();
    if (!tel || tel.length < TELE.len) return;
    lastTelemetry = tel;

    // Sonogram column update when enabled and not paused
    if (sonogramOn && engine.getParam(PID.analyzerPaused) < 0.5) {
      pushSonogramColumn(tel);
    }

    // Update right-hand meters
    const dbToPct = (db) => Math.max(0, Math.min(100, ((db + 60) / 60) * 100));
    const inL = linToDb(tel[TELE.meterInL]);
    const inR = linToDb(tel[TELE.meterInR]);
    const outL = linToDb(tel[TELE.meterOutL]);
    const outR = linToDb(tel[TELE.meterOutR]);
    meterIn.fills[0].style.height = `${dbToPct(inL)}%`;
    meterIn.fills[1].style.height = `${dbToPct(inR)}%`;
    meterIn.val.textContent = inL <= -60 && inR <= -60 ? '-inf' : Math.max(inL, inR).toFixed(1);

    meterOut.fills[0].style.height = `${dbToPct(outL)}%`;
    meterOut.fills[1].style.height = `${dbToPct(outR)}%`;
    meterOut.val.textContent = outL <= -60 && outR <= -60 ? '-inf' : Math.max(outL, outR).toFixed(1);

    const grDb = tel[TELE.totalGr];
    meterGr.fills[0].style.height = `${Math.max(0, Math.min(100, (Math.abs(grDb) / 24) * 100))}%`;
    meterGr.val.textContent = `${grDb.toFixed(1)}`;

    // Tracked Pitch readout
    const pitchHz = tel[TELE.pitchHz];
    const pitchText = pitchHz >= 20 ? `${pitchHz.toFixed(1)} Hz (${noteName(pitchHz)})` : '-- Hz';
    pitchBadge.textContent = `Pitch: ${pitchText}`;
    if (selectedModIdx !== null) {
      modTrackedPitchReadout.textContent = `Tracked Pitch: ${pitchText}`;
    }

    // Selected band Detector Level meter
    if (phoneMode || selectedInspectorTab === 'Dynamics') {
      const detDb = tel[TELE.bandDetLevel + selectedBand];
      detMeterFill.style.width = `${dbToPct(detDb)}%`;
      detMeterBox.valEl.textContent = detDb <= -80 ? '-inf' : `${detDb.toFixed(1)} dB`;
    }

    // Auto-EQ recording LEDs & readiness
    syncAutoEqUi();

    // Redraw interactive EQ graph
    drawCanvas();
  };

  // Subscribe to engine refresh events
  engine.on?.('preset', () => syncAll());
  engine.on?.('refresh', () => {
    if (!suppressRefresh) syncAll();
  });
  engine.on?.('param', (id) => {
    if (id >= 400) {
      if (phoneSyncHook) phoneSyncHook(true);
      drawCanvas();
    }
  });


  // ---------------------------------------------------------------------------
  // 9b. Phone layout: sticky graph, band chips, collapsible control cards
  // ---------------------------------------------------------------------------
  const phoneMql = typeof window !== 'undefined' && window.matchMedia
    ? window.matchMedia('(max-width: 599.98px), (max-height: 520px) and (orientation: landscape)')
    : null;
  let phoneUi = null;
  const phoneMoves = [];

  const phoneMove = (node, dest) => {
    const ph = document.createComment('');
    node.parentNode.insertBefore(ph, node);
    phoneMoves.push({ node, ph });
    dest.appendChild(node);
  };

  const buildPhoneUi = () => {
    const mob = document.createElement('div');
    mob.className = 'meq-mob';
    const cards = [];
    const mkCard = (id, title, defaultOpen, summary) => {
      const card = document.createElement('section');
      card.className = 'meq-mcard';
      const head = document.createElement('div');
      head.className = 'meq-mcard-head';
      const t = document.createElement('span');
      t.className = 'meq-mcard-title';
      t.textContent = title;
      head.appendChild(t);
      const body = document.createElement('div');
      body.className = 'meq-mcard-body';
      card.append(head, body);
      const api = makeCollapsible(card, head, body, { id, group: 'eq', defaultOpen, summary });
      mob.appendChild(card);
      cards.push(api);
      return { card, body, api };
    };
    const bandName = () => `Band ${selectedBand + 1}`;
    const pv = (k) => engine.getParam(bPid(selectedBand, k));

    const cBand = mkCard('eq-band', 'Band', true, () => {
      const type = FILTER_NAMES[Math.round(pv(1))] || '';
      return `${bandName()} · ${type} · ${fmtFreq(pv(2))} · ${fmtDb(pv(3))} · Q ${pv(4).toFixed(2)}`;
    });
    const cDyn = mkCard('eq-dynamics', 'Dynamics', false, () => (
      `${bandName()} · ${pv(7) >= 0.5 ? 'On' : 'Off'} · ${fmtDb(pv(8))} · thr ${fmtThresh(pv(9))} · atk ${fmtMs(pv(11))} · rel ${fmtMs(pv(12))}`
    ));
    const cHarm = mkCard('eq-harmonics', 'Harmonics', false, () => (
      `${bandName()} · depth ${(pv(25) * 100).toFixed(0)}% · ${Math.round(pv(28))} harm`
    ));
    const cGlobal = mkCard('eq-global', 'Global / Output', false, () => (
      `${engine.getParam(PID.enabled) >= 0.5 ? 'Active' : 'Bypassed'} · mix ${(engine.getParam(PID.dryWet) * 100).toFixed(0)}% · in ${fmtDb(engine.getParam(PID.inputGain))} · out ${fmtDb(engine.getParam(PID.outputGain))}`
    ));
    const cView = mkCard('eq-view', 'Graph & tools', false, () => (
      `${analyzerOn ? 'Analyzer on' : 'Analyzer off'} · ${activeAreaPreset}`
    ));
    const cMods = mkCard('eq-mods', 'Meters & modulators', false, () => {
      let n = 0;
      for (let m = 0; m < 4; m++) if (engine.getParam(mPid(m, 0)) >= 0.5) n++;
      return `${n} of 4 mods on`;
    });
    const cAuto = mkCard('eq-auto', 'Automatic EQ', false, () => (autoEqStatus.textContent || 'Idle'));
    const cPre = mkCard('eq-presets', 'Slots & history', false, () => 'A–H · A/B · undo');

    const mrow = document.createElement('div');
    mrow.className = 'meq-mrow';

    const graphHead = document.createElement('div');
    graphHead.className = 'meq-graph-toggle';
    graphHead.setAttribute('aria-label', 'Graph');
    const stageApi = makeCollapsible(stage, graphHead, canvasWrap, { id: 'eq-graph', defaultOpen: true });
    cards.push(stageApi);

    const chips = document.createElement('div');
    chips.className = 'meq-chips';
    chips.setAttribute('role', 'group');
    chips.setAttribute('aria-label', 'Bands');
    const chipEls = [];
    for (let b = 0; b < 7; b++) {
      const c = document.createElement('button');
      c.type = 'button';
      c.className = 'meq-chip';
      c.style.setProperty('--chip-c', BAND_COLORS[b]);
      c.innerHTML = `<span class="meq-chip-n">${b + 1}</span><span class="meq-chip-s"></span>`;
      c.addEventListener('click', () => {
        selectedBand = b;
        syncAll();
      });
      chips.appendChild(c);
      chipEls.push(c);
    }

    const syncChips = () => {
      for (let b = 0; b < 7; b++) {
        const en = engine.getParam(bPid(b, 0)) >= 0.5;
        const c = chipEls[b];
        c.classList.toggle('is-selected', b === selectedBand);
        c.classList.toggle('is-off', !en);
        c.setAttribute('aria-pressed', b === selectedBand ? 'true' : 'false');
        c.setAttribute('aria-label', `Band ${b + 1} ${en ? 'on' : 'off'}`);
        c.lastChild.textContent = en ? 'ON' : 'OFF';
      }
      const sel = chipEls[selectedBand];
      if (sel && chips.clientWidth) {
        const want = sel.offsetLeft - (chips.clientWidth - sel.offsetWidth) / 2;
        if (Math.abs(chips.scrollLeft - want) > 1) chips.scrollLeft = Math.max(0, want);
      }
    };

    const enter = () => {
      root.classList.add('meq-phone');
      stage.append(chips, graphHead);
      stage.classList.add('is-collapsible');
      stage.classList.toggle('is-collapsed', !stageApi.isOpen());
      canvasWrap.hidden = !stageApi.isOpen();
      phoneMove(paneFilter, cBand.body);
      phoneMove(btnInspBandEnable, paneFilter);
      phoneMove(paneDyn, cDyn.body);
      phoneMove(paneHarm, cHarm.body);
      cGlobal.body.appendChild(mrow);
      [btnBypass, btnAgc, btnLimiter, btnMs].forEach((n) => phoneMove(n, mrow));
      [knobStrip, barStrip, hpGrp, lpGrp].forEach((n) => phoneMove(n, cGlobal.body));
      phoneMove(graphCtrls, cView.body);
      phoneMove(bandsHdrActions, cView.body);
      phoneMove(sidePanel, cMods.body);
      phoneMove(modInspector, cMods.body);
      phoneMove(autoEqStatus, cAuto.body);
      phoneMove(autoEqBody, cAuto.body);
      phoneMove(utilsGroup, cPre.body);
      root.appendChild(mob);
    };
    const leave = () => {
      root.classList.remove('meq-phone');
      for (let i = phoneMoves.length - 1; i >= 0; i--) {
        const { node, ph } = phoneMoves[i];
        if (ph.parentNode) ph.parentNode.insertBefore(node, ph);
        ph.remove();
      }
      phoneMoves.length = 0;
      chips.remove();
      graphHead.remove();
      stage.classList.remove('is-collapsed', 'is-collapsible');
      canvasWrap.hidden = false;
      mob.remove();
    };
    const refresh = (full) => {
      syncChips();
      if (full) cards.forEach((c) => c.refreshSummary());
    };
    return { enter, leave, refresh, cards };
  };

  const measureChrome = () => {
    if (!phoneMode) return;
    let top = 0;
    let bottom = window.innerHeight;
    const vh = window.innerHeight;
    document.querySelectorAll('.app-header, .app-nav, .app-nav .synth-subtabs').forEach((el) => {
      const cs = getComputedStyle(el);
      if (cs.display === 'contents' || cs.display === 'none' || (cs.position !== 'sticky' && cs.position !== 'fixed')) return;
      const r = el.getBoundingClientRect();
      if (r.height <= 0 || r.top > vh / 2) return;
      top = Math.max(top, (parseFloat(cs.top) || 0) + r.height);
    });
    document.querySelectorAll('.keyboard-dock, .nav-groups').forEach((el) => {
      const cs = getComputedStyle(el);
      if (cs.display === 'none' || cs.position !== 'fixed') return;
      const r = el.getBoundingClientRect();
      if (r.height > 0 && r.top > vh / 2) bottom = Math.min(bottom, r.top);
    });
    const h = Math.max(200, bottom - top);
    root.style.setProperty('--meq-top', `${Math.round(top)}px`);
    root.style.setProperty('--meq-pane-h', `${Math.round(h)}px`);
    root.style.setProperty('--meq-stage-h', `${Math.round(stage.offsetHeight)}px`);
  };

  const applyPhoneMode = () => {
    const want = !!(phoneMql && phoneMql.matches);
    if (want === phoneMode) {
      measureChrome();
      return;
    }
    phoneMode = want;
    if (want) {
      if (!phoneUi) phoneUi = buildPhoneUi();
      phoneUi.enter();
      phoneSyncHook = phoneUi.refresh;
    } else {
      phoneSyncHook = null;
      if (phoneUi) phoneUi.leave();
      root.style.removeProperty('--meq-top');
      root.style.removeProperty('--meq-pane-h');
    }
    measureChrome();
    syncAll();
    resize();
  };

  if (phoneMql) {
    if (phoneMql.addEventListener) phoneMql.addEventListener('change', applyPhoneMode);
    window.addEventListener('resize', measureChrome);
    window.addEventListener('orientationchange', measureChrome);
    container.addEventListener('card-toggle', () => {
      measureChrome();
      resize();
    });
    if (typeof ResizeObserver !== 'undefined') {
      new ResizeObserver(() => measureChrome()).observe(container);
    }
    applyPhoneMode();
    setTimeout(measureChrome, 400);
  }

  // Initial sync & layout
  syncAll();
  resize();

  return {
    syncAll,
    renderFrame,
    resize,
  };
}
