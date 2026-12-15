//! Named parameter ids for the UI. Each id carries the name the parameter table gives it, so a renumbered
//! parameter fails `ids_name_the_parameters_they_point_at`.

macro_rules! ids {
    ($table:ident: $($name:ident = $id:literal => $label:literal,)*) => {
        $(pub const $name: u32 = $id;)*
        pub const $table: &[(&str, u32, &str)] = &[$((stringify!($name), $id, $label),)*];
    };
}

macro_rules! offsets {
    ($table:ident: $($name:ident = $v:literal,)*) => {
        $(pub const $name: u32 = $v;)*
        pub const $table: &[(&str, u32)] = &[$((stringify!($name), $v),)*];
    };
}

/// Synth and EQ parameters (`PARAM_ID` in the UI).
pub mod param {
    ids! { IDS:
        MASTER_GAIN = 0 => "Master Gain",
        BPM = 1 => "BPM",
        MONO = 2 => "Mono Mode",
        GLIDE_MS = 3 => "Glide Time",
        PITCH_BEND_ST = 4 => "Pitch Bend",
        FILTER_SERIES = 5 => "Filter Series",
        PATTERN_PLAY = 8 => "Pattern Play",
        PATTERN_IDX = 9 => "Pattern Index",
        LEGATO = 18 => "Legato",
        PORTA_ALWAYS = 19 => "Porta Always",
        MACRO_1 = 10 => "Macro 1",
        MACRO_2 = 11 => "Macro 2",
        MACRO_3 = 12 => "Macro 3",
        MACRO_4 = 13 => "Macro 4",
        MOD_WHEEL = 1800 => "Mod Wheel",
        AFTERTOUCH = 1801 => "Aftertouch",
        PORTA_CURVE = 1803 => "Porta Curve",
        PORTA_SCALED = 1804 => "Porta Scaled",
        NOTE_FOLLOWS_PORTA = 1805 => "Note Source Follows Porta",
        ENV_LEGATO_INV_BASE = 1806 => "ENV 1 Legato Inverted",
        DISABLE_SMOOTHING = 1852 => "Disable Smoothing",
        OSC_STACK_BASE = 1810 => "OSC A Unison Stack",
        OSC_WT_SMOOTH_BASE = 1813 => "OSC A WT Pos Smooth",
        OSC_SYNC_VAR_BASE = 1816 => "OSC A Warp Var",
        MOD_SLOT_OUTPUT_BASE = 1820 => "Matrix 1 Output",
        OSC_SAMPLE_BASE = 2200 => "OSC A Sample Start",
        OSC_PANEL_BASE = 2500 => "OSC A Scan",
        OSC_MS_BASE = 5700 => "OSC A Multisample Env Override",
        OSC_SX_BASE = 5740 => "OSC A Loop Crossfade",
        OSC_A_ENABLED = 100 => "OSC A Enabled",
        OSC_A_MODE = 101 => "OSC A Mode",
        OSC_A_BANK = 102 => "OSC A Bank",
        OSC_A_OCTAVE = 103 => "OSC A Octave",
        OSC_A_SEMITONE = 104 => "OSC A Semitone",
        OSC_A_FINE = 105 => "OSC A Fine",
        OSC_A_WT_POS = 106 => "OSC A WT Pos",
        OSC_A_UNISON = 107 => "OSC A Unison",
        OSC_A_DETUNE = 108 => "OSC A Detune",
        OSC_A_BLEND = 109 => "OSC A Blend",
        OSC_A_SPREAD = 110 => "OSC A Spread",
        OSC_A_PHASE = 111 => "OSC A Phase",
        OSC_A_PHASE_RAND = 112 => "OSC A Phase Rand",
        OSC_A_WARP1_MODE = 113 => "OSC A Warp 1 Mode",
        OSC_A_WARP1_AMT = 114 => "OSC A Warp 1 Amt",
        OSC_A_WARP2_MODE = 115 => "OSC A Warp 2 Mode",
        OSC_A_WARP2_AMT = 116 => "OSC A Warp 2 Amt",
        OSC_A_PAN = 117 => "OSC A Pan",
        OSC_A_LEVEL = 118 => "OSC A Level",
        OSC_A_ROUTE = 119 => "OSC A Route",
        OSC_B_ENABLED = 120 => "OSC B Enabled",
        OSC_B_MODE = 121 => "OSC B Mode",
        OSC_B_BANK = 122 => "OSC B Bank",
        OSC_B_OCTAVE = 123 => "OSC B Octave",
        OSC_B_SEMITONE = 124 => "OSC B Semitone",
        OSC_B_FINE = 125 => "OSC B Fine",
        OSC_B_WT_POS = 126 => "OSC B WT Pos",
        OSC_B_UNISON = 127 => "OSC B Unison",
        OSC_B_DETUNE = 128 => "OSC B Detune",
        OSC_B_BLEND = 129 => "OSC B Blend",
        OSC_B_SPREAD = 130 => "OSC B Spread",
        OSC_B_PHASE = 131 => "OSC B Phase",
        OSC_B_PHASE_RAND = 132 => "OSC B Phase Rand",
        OSC_B_WARP1_MODE = 133 => "OSC B Warp 1 Mode",
        OSC_B_WARP1_AMT = 134 => "OSC B Warp 1 Amt",
        OSC_B_WARP2_MODE = 135 => "OSC B Warp 2 Mode",
        OSC_B_WARP2_AMT = 136 => "OSC B Warp 2 Amt",
        OSC_B_PAN = 137 => "OSC B Pan",
        OSC_B_LEVEL = 138 => "OSC B Level",
        OSC_B_ROUTE = 139 => "OSC B Route",
        OSC_C_ENABLED = 140 => "OSC C Enabled",
        OSC_C_MODE = 141 => "OSC C Mode",
        OSC_C_BANK = 142 => "OSC C Bank",
        OSC_C_OCTAVE = 143 => "OSC C Octave",
        OSC_C_SEMITONE = 144 => "OSC C Semitone",
        OSC_C_FINE = 145 => "OSC C Fine",
        OSC_C_WT_POS = 146 => "OSC C WT Pos",
        OSC_C_UNISON = 147 => "OSC C Unison",
        OSC_C_DETUNE = 148 => "OSC C Detune",
        OSC_C_BLEND = 149 => "OSC C Blend",
        OSC_C_SPREAD = 150 => "OSC C Spread",
        OSC_C_PHASE = 151 => "OSC C Phase",
        OSC_C_PHASE_RAND = 152 => "OSC C Phase Rand",
        OSC_C_WARP1_MODE = 153 => "OSC C Warp 1 Mode",
        OSC_C_WARP1_AMT = 154 => "OSC C Warp 1 Amt",
        OSC_C_WARP2_MODE = 155 => "OSC C Warp 2 Mode",
        OSC_C_WARP2_AMT = 156 => "OSC C Warp 2 Amt",
        OSC_C_PAN = 157 => "OSC C Pan",
        OSC_C_LEVEL = 158 => "OSC C Level",
        OSC_C_ROUTE = 159 => "OSC C Route",
        SUB_ENABLED = 160 => "Sub Enabled",
        SUB_SHAPE = 161 => "Sub Shape",
        SUB_OCTAVE = 162 => "Sub Octave",
        SUB_LEVEL = 163 => "Sub Level",
        SUB_PAN = 164 => "Sub Pan",
        SUB_DIRECT_OUT = 165 => "Sub Direct Out",
        VELO_AMP = 2400 => "Velocity > Amp",
        POLY = 2401 => "Polyphony",
        LIMIT_SAME_NOTE = 2402 => "Limit Same Note Poly",
        STEAL_PRIORITY = 2403 => "Voice Steal Priority",
        SUB_ROUTE = 2404 => "Sub Output Route",
        ENV_STAGE_CURVE_BASE = 2410 => "ENV 1 Attack Curve",
        ENV_EXTRA_BASE = 4600 => "ENV 1 Start",
        NOISE_ENABLED = 170 => "Noise Enabled",
        NOISE_TYPE = 171 => "Noise Type",
        NOISE_LEVEL = 172 => "Noise Level",
        NOISE_PITCH = 173 => "Noise Pitch",
        NOISE_ONE_SHOT = 174 => "Noise One-Shot",
        NOISE_ROUTE = 175 => "Noise Route",
        FILTER1_ENABLED = 180 => "Filter 1 Enabled",
        FILTER1_TYPE = 181 => "Filter 1 Type",
        FILTER1_CUTOFF = 182 => "Filter 1 Cutoff",
        FILTER1_RES = 183 => "Filter 1 Res",
        FILTER1_DRIVE = 184 => "Filter 1 Drive",
        FILTER1_FAT = 185 => "Filter 1 Fat",
        FILTER1_MIX = 186 => "Filter 1 Mix",
        FILTER1_KEYTRACK = 187 => "Filter 1 Keytrack",
        FILTER1_PAN = 188 => "Filter 1 Pan",
        FILTER1_CLEAN = 189 => "Filter 1 Drive Clean",
        FILTER2_ENABLED = 190 => "Filter 2 Enabled",
        FILTER2_TYPE = 191 => "Filter 2 Type",
        FILTER2_CUTOFF = 192 => "Filter 2 Cutoff",
        FILTER2_RES = 193 => "Filter 2 Res",
        FILTER2_DRIVE = 194 => "Filter 2 Drive",
        FILTER2_FAT = 195 => "Filter 2 Fat",
        FILTER2_MIX = 196 => "Filter 2 Mix",
        FILTER2_KEYTRACK = 197 => "Filter 2 Keytrack",
        FILTER2_PAN = 198 => "Filter 2 Pan",
        FILTER2_CLEAN = 199 => "Filter 2 Drive Clean",
        ENV1_ATK = 200 => "ENV 1 Attack",
        ENV1_HOLD = 201 => "ENV 1 Hold",
        ENV1_DEC = 202 => "ENV 1 Decay",
        ENV1_SUS = 203 => "ENV 1 Sustain",
        ENV1_REL = 204 => "ENV 1 Release",
        ENV2_ATK = 210 => "ENV 2 Attack",
        ENV2_HOLD = 211 => "ENV 2 Hold",
        ENV2_DEC = 212 => "ENV 2 Decay",
        ENV2_SUS = 213 => "ENV 2 Sustain",
        ENV2_REL = 214 => "ENV 2 Release",
        ENV3_ATK = 220 => "ENV 3 Attack",
        ENV3_HOLD = 221 => "ENV 3 Hold",
        ENV3_DEC = 222 => "ENV 3 Decay",
        ENV3_SUS = 223 => "ENV 3 Sustain",
        ENV3_REL = 224 => "ENV 3 Release",
        LFO1_MODE = 230 => "LFO 1 Mode",
        LFO1_SHAPE = 231 => "LFO 1 Shape",
        LFO1_TRIG = 232 => "LFO 1 Trig",
        LFO1_RATE_HZ = 233 => "LFO 1 Rate",
        LFO1_BPM_SYNC = 234 => "LFO 1 BPM Sync",
        LFO1_SYNC_DIV = 235 => "LFO 1 Sync Div",
        LFO1_SMOOTH = 236 => "LFO 1 Smooth",
        LFO1_PHASE = 237 => "LFO 1 Phase",
        LFO2_MODE = 240 => "LFO 2 Mode",
        LFO2_SHAPE = 241 => "LFO 2 Shape",
        LFO2_TRIG = 242 => "LFO 2 Trig",
        LFO2_RATE_HZ = 243 => "LFO 2 Rate",
        LFO2_BPM_SYNC = 244 => "LFO 2 BPM Sync",
        LFO2_SYNC_DIV = 245 => "LFO 2 Sync Div",
        LFO2_SMOOTH = 246 => "LFO 2 Smooth",
        LFO2_PHASE = 247 => "LFO 2 Phase",
        LFO3_MODE = 250 => "LFO 3 Mode",
        LFO3_SHAPE = 251 => "LFO 3 Shape",
        LFO3_TRIG = 252 => "LFO 3 Trig",
        LFO3_RATE_HZ = 253 => "LFO 3 Rate",
        LFO3_BPM_SYNC = 254 => "LFO 3 BPM Sync",
        LFO3_SYNC_DIV = 255 => "LFO 3 Sync Div",
        LFO3_SMOOTH = 256 => "LFO 3 Smooth",
        LFO3_PHASE = 257 => "LFO 3 Phase",
        LFO4_MODE = 260 => "LFO 4 Mode",
        LFO4_SHAPE = 261 => "LFO 4 Shape",
        LFO4_TRIG = 262 => "LFO 4 Trig",
        LFO4_RATE_HZ = 263 => "LFO 4 Rate",
        LFO4_BPM_SYNC = 264 => "LFO 4 BPM Sync",
        LFO4_SYNC_DIV = 265 => "LFO 4 Sync Div",
        LFO4_SMOOTH = 266 => "LFO 4 Smooth",
        LFO4_PHASE = 267 => "LFO 4 Phase",
        FX_DIST_EN = 270 => "Dist Enabled",
        FX_DIST_TYPE = 271 => "Dist Type",
        FX_DIST_DRIVE = 272 => "Dist Drive",
        FX_DIST_MIX = 273 => "Dist Mix",
        FX_DIST_SPLIT_HZ = 274 => "Dist Split Hz",
        FX_HYPER_EN = 275 => "Hyper Enabled",
        FX_HYPER_MIX = 276 => "Hyper Mix",
        FX_HYPER_DETUNE = 277 => "Hyper Detune",
        FX_DIM_SIZE = 278 => "Dim Size",
        FX_DIM_MIX = 279 => "Dim Mix",
        FX_OTT_EN = 280 => "OTT Enabled",
        FX_OTT_DEPTH = 281 => "OTT Depth",
        FX_OTT_TIME = 282 => "OTT Time",
        FX_DELAY_EN = 283 => "Delay Enabled",
        FX_DELAY_MS = 284 => "Delay Time",
        FX_DELAY_FB = 285 => "Delay Feedback",
        FX_DELAY_MIX = 286 => "Delay Mix",
        FX_MONO_BELOW_HZ = 287 => "Mono Below",
        EQ_ENABLED = 400 => "EQ Enabled",
        EQ_DRY_WET = 401 => "EQ Dry/Wet",
        EQ_SHIFT_ST = 402 => "EQ Shift",
        EQ_INPUT_GAIN_DB = 403 => "EQ Input Gain",
        EQ_OUTPUT_GAIN_DB = 404 => "EQ Output Gain",
        EQ_SOFT_SAT = 405 => "EQ Saturation",
        EQ_ANALOG = 406 => "EQ Analog",
        EQ_SMOOTHNESS_PCT = 407 => "EQ Smoothness",
        EQ_NONLINEAR_GAIN = 408 => "EQ Nonlinear Gain",
        EQ_MS_MODE = 409 => "EQ M/S Mode",
        EQ_AGC = 410 => "EQ AGC",
        EQ_SAFETY_LIMITER = 411 => "EQ Safety Limiter",
        EQ_HP_ENABLED = 412 => "EQ HP Enabled",
        EQ_HP_FREQ = 413 => "EQ HP Freq",
        EQ_HP_SLOPE_DB = 414 => "EQ HP Slope",
        EQ_LP_ENABLED = 415 => "EQ LP Enabled",
        EQ_LP_FREQ = 416 => "EQ LP Freq",
        EQ_LP_SLOPE_DB = 417 => "EQ LP Slope",
        EQ_AUTO_LISTEN_ACTIVE = 418 => "Auto-Listen Active",
        EQ_AUTO_LISTEN_FREQ = 419 => "Auto-Listen Freq",
        EQ_AUTO_LISTEN_Q = 420 => "Auto-Listen Q",
        EQ_AUTO_EQ_MAX_BANDS = 421 => "Auto-EQ Max Bands",
        EQ_ANALYZER_PAUSED = 422 => "Analyzer Paused",
        KB_TRANSPOSE = 1507 => "Keyboard Transpose",
        KB_KEY = 1508 => "Keyboard Key",
        KB_SCALE = 1509 => "Keyboard Scale",
        SOFT_CLIP_DRIVE = 8000 => "Soft Clip Drive",
        SOFT_CLIP_THRESH = 8001 => "Soft Clip Threshold",
        SOFT_CLIP_POST = 8002 => "Soft Clip Post",
        SOFT_CLIP_MIX = 8003 => "Soft Clip Mix",
        VOICE_CTL_ON = 8010 => "Voice Control On",
        VOICE_CTL_DETUNE_BASE = 8011 => "Voice 1 Detune",
        VOICE_CTL_PAN_BASE = 8019 => "Voice 1 Pan",
        VOICE_CTL_MOD_BASE = 8027 => "Voice 1 Mod",
        PER_NOTE_RAND_CUT = 8035 => "Per-Note Rand Cutoff",
        PER_NOTE_RAND_TUN = 8036 => "Per-Note Rand Tune",
        PER_NOTE_RAND_PAN = 8037 => "Per-Note Rand Pan",
        PER_NOTE_RAND_VOL = 8038 => "Per-Note Rand Volume",
        ACID_BASS_WAVE = 8050 => "Acid Bass Wave",
        ACID_BASS_CUTOFF = 8051 => "Acid Bass Cutoff",
        ACID_BASS_RESO = 8052 => "Acid Bass Resonance",
        ACID_BASS_ENV_MOD = 8053 => "Acid Bass Env Mod",
        ACID_BASS_DECAY = 8054 => "Acid Bass Decay",
        ACID_BASS_ACCENT = 8055 => "Acid Bass Accent",
        ACID_BASS_GLIDE = 8056 => "Acid Bass Glide",
        ACID_BASS_LEVEL = 8057 => "Acid Bass Level",
        ACID_BASS_BUS = 8058 => "Acid Bass Bus",
        DRUM_PLAYING = 8100 => "Drum Playing",
        DRUM_PATTERN = 8101 => "Drum Active Pattern",
        DRUM_CHAIN_ON = 8102 => "Drum Chain Enabled",
        DRUM_CHAIN_LEN = 8103 => "Drum Chain Length",
        DRUM_LEVEL = 8104 => "Drum Level",
        DRUM_BUS = 8105 => "Drum Bus",
        DRUM_KIT = 8106 => "Drum Kit",
        DRUM_VOICE_BASE = 8108 => "Drum KICK 1 Trans",
    }

    // Field offsets inside an EQ band (500 + band * 30 + k) and an EQ modulator (720 + mod * 8 + k), and strides.
    offsets! { OFFSETS:
        OSC_SAMPLE_STRIDE = 12,
        OSC_PANEL_STRIDE = 20,
        OSC_MS_STRIDE = 12,
        OSC_SX_STRIDE = 40,
        EQ_BAND_K_ENABLED = 0,
        EQ_BAND_K_FILTER_TYPE = 1,
        EQ_BAND_K_FREQ_HZ = 2,
        EQ_BAND_K_GAIN_DB = 3,
        EQ_BAND_K_Q = 4,
        EQ_BAND_K_SLOPE = 5,
        EQ_BAND_K_CHANNEL = 6,
        EQ_BAND_K_DYN_ENABLED = 7,
        EQ_BAND_K_DYN_GAIN_DB = 8,
        EQ_BAND_K_THRESHOLD_DB = 9,
        EQ_BAND_K_LEVEL_GAIN_DB = 10,
        EQ_BAND_K_ATTACK_MS = 11,
        EQ_BAND_K_RELEASE_MS = 12,
        EQ_BAND_K_TRANSIENT_MIX = 13,
        EQ_BAND_K_RMS_MS = 14,
        EQ_BAND_K_PEAK_HOLD_MS = 15,
        EQ_BAND_K_DET_DELAY_MS = 16,
        EQ_BAND_K_LINK_CH = 17,
        EQ_BAND_K_DET_MODE = 18,
        EQ_BAND_K_INPUT_TAP = 20,
        EQ_BAND_K_SHAPE = 21,
        EQ_BAND_K_BP_ENABLED = 22,
        EQ_BAND_K_BP_FREQ = 23,
        EQ_BAND_K_BP_Q = 24,
        EQ_BAND_K_HARM_DEPTH = 25,
        EQ_BAND_K_HARM_LINEAR = 26,
        EQ_BAND_K_HARM_SEMITONES = 27,
        EQ_BAND_K_HARM_MAX_COUNT = 28,
        EQ_BAND_K_HARM_GRID_MASK = 29,
        EQ_MOD_K_ENABLED = 0,
        EQ_MOD_K_MODE = 1,
        EQ_MOD_K_TARGET_BAND = 2,
        EQ_MOD_K_TARGET_PARAM = 3,
        EQ_MOD_K_RATE_HZ = 4,
        EQ_MOD_K_DEPTH = 5,
        EQ_MOD_K_PITCH_OFFSET_ST = 6,
        SC_EQ_SRC = 2810,
        SC_EQ_LISTEN = 2817,
        DRUM_VOICE_STRIDE = 6,
    }
}

/// First id of each mixer control (`MIX_PARAM` in the UI); per-channel controls follow their base.
pub mod mix {
    offsets! { IDS:
        BALANCE = 2300,
        SUB_ROUTE = 2305,
        SEND = 2310,
        FILTER_LEVEL = 2330,
        FILTER_OUT = 2332,
        BUS_LEVEL = 2340,
        BUS_OUT = 2342,
        MAIN_LEVEL = 2344,
        DIRECT_LEVEL = 2345,
    }
}

/// Arp and clip parameters (`SEQ_ID` in the UI).
pub mod seq {
    ids! { IDS:
        ARP_ON = 1500 => "Arp On",
        ARP_GATE = 1504 => "Arp Gate",
        SWING = 1505 => "Arp Swing",
        ARP_LATCH = 1506 => "Arp Latch",
        KB_TRANSPOSE = 1507 => "Keyboard Transpose",
        KB_KEY = 1508 => "Keyboard Key",
        KB_SCALE = 1509 => "Keyboard Scale",
        BEND_UP = 1510 => "Pitch Bend Up Range",
        BEND_DOWN = 1511 => "Pitch Bend Down Range",
        PITCH_WHEEL = 1512 => "Pitch Wheel",
        KB_HOLD = 1513 => "Keyboard Hold",
        CLIP_SLOT = 1514 => "Clip Slot",
        CLIP_TRIGGER_MODE = 1515 => "Clip Trigger Mode",
        CLIP_TRIG_OCTAVE = 1516 => "Clip Trigger Octave",
        ARP_TRIG_OCTAVE = 1517 => "Arp Trigger Octave",
        SWING_DIV = 3711 => "Swing Division",
        ARP_SHAPE = 1900 => "Arp Shape",
        ARP_RATE_HZ_MODE = 1901 => "Arp Rate Hz Mode",
        ARP_RATE = 1902 => "Arp Rate",
        ARP_RATE_HZ = 1903 => "Arp Rate Hz",
        ARP_TRIP = 1904 => "Arp Triplet",
        ARP_DOT = 1905 => "Arp Dotted",
        ARP_SHIFT = 1906 => "Arp Shift",
        ARP_RANGE = 1907 => "Arp Range",
        ARP_RANGE_SHAPE = 1908 => "Arp Range Shape",
        ARP_THRU = 1909 => "Arp Thru",
        ARP_OFFSET = 1910 => "Arp Offset",
        ARP_REPEATS = 1911 => "Arp Repeats",
        ARP_CHANCE = 1912 => "Arp Chance",
        ARP_CHANCE_PRE = 1913 => "Arp Chance Pre",
        ARP_RT_LAUNCH = 1914 => "Arp Retrig Launch",
        ARP_RT_RATE_ON = 1915 => "Arp Retrig Rate On",
        ARP_RT_RATE = 1916 => "Arp Retrig Rate",
        ARP_RT_NOTE = 1917 => "Arp Retrig Note",
        ARP_RT_FIRST = 1918 => "Arp Retrig First",
        ARP_VEL_ON = 1919 => "Arp Velocity On",
        ARP_VEL_RETRIG = 1920 => "Arp Velocity Retrig",
        ARP_VEL_DECAY = 1921 => "Arp Velocity Decay",
        ARP_VEL_TARGET = 1922 => "Arp Velocity Target",
        ARP_LAUNCH_QUANT = 1923 => "Arp Launch Quant",
        ARP_SLOT = 1924 => "Arp Slot",
        CLIP_LOOP_START = 1925 => "Clip Loop Start",
        CLIP_LOOP_END = 1926 => "Clip Loop End",
        CLIP_OFFSET = 1927 => "Clip Offset",
        CLIP_FEEL = 1928 => "Clip Rate Feel",
        CLIP_ON = 1929 => "Clip On",
        CLIP_LENGTH = 1930 => "Clip Length",
        CLIP_KB_SPAN = 1931 => "Clip KB Span",
        CLIP_TRANS = 1932 => "Clip Transpose",
        CLIP_MODE = 1933 => "Clip Mode",
        CLIP_TIME = 1934 => "Clip Time",
        CLIP_RATE = 1935 => "Clip Rate",
        CLIP_LAUNCH_QUANT = 1936 => "Clip Launch Quant",
        CLIP_RETRIG = 1937 => "Clip Retrig",
        CLIP_VELO_TRIG = 1938 => "Clip Velo Trig",
        CLIP_NOTE_GATE = 1939 => "Clip Note Gate",
        CLIP_NOTE_BASE = 1940 => "Clip Note 1",
        CLIP_OFFSET_QUANT = 5000 => "Clip Offset Quant",
        ARP_PAT_LENGTH = 5010 => "Arp Pattern Length",
        ARP_PAT_MODE = 5011 => "Arp Pattern Mode",
        ARP_PAT_TIME = 5012 => "Arp Pattern Time",
        ARP_STEP_MODE = 5013 => "Arp Step Mode",
        ARP_WRAP = 5014 => "Arp Wrap",
        ARP_WRAP_PITCH = 5015 => "Arp Wrap Pitch",
        ARP_WRAP_RANGE = 5016 => "Arp Wrap Range",
        ARP_ACCENT = 5017 => "Arp Accent",
        ARP_KEY_LO = 5018 => "Arp Key Low",
        ARP_KEY_HI = 5019 => "Arp Key High",
        ARP_VEL_LO = 5020 => "Arp Velocity Low",
        ARP_VEL_HI = 5021 => "Arp Velocity High",
        ARP_PAT_NOTE_BASE = 5100 => "Arp Pattern Note 1",
        ARP_PAT_LANE_BASE = 5200 => "Arp Pattern Lane 1",
        CLIP_LANE_BASE = 5400 => "Clip Macro Point 1",
        ARP_AUTO_TARGET_BASE = 5026 => "Arp Automation Lane 1 Target",
        ARP_AUTO_STEP_BASE = 5300 => "Arp Automation Step 1",
        CLIP_PLAY = 8 => "Pattern Play",
    }

    // Sizes the pages lay out by.
    offsets! { LIMITS:
        CLIP_NOTES = 1024,
        CLIP_MAX_BARS = 16,
        CLIP_LANE_POINTS = 64,
        CLIP_LANE_MACROS = 8,
        CLIP_LANE_VALUE_MAX = 127,
        ARP_AUTO_LANES = 3,
        ARP_AUTO_STEP_MAX = 200,
        SLOTS = 12,
        ARP_PAT_NOTES = 64,
        ARP_PAT_STEPS = 64,
        ARP_PAT_ROW_MAX = 24,
        ARP_PAT_ROW_SPAN = 37,
    }
}

/// (group, name, id) of every exported id, in declaration order.
pub fn exported() -> Vec<(&'static str, &'static str, u32)> {
    let p = param::IDS.iter().map(|&(n, id, _)| ("PARAM_ID", n, id));
    let o = param::OFFSETS.iter().map(|&(n, v)| ("PARAM_ID", n, v));
    let s = seq::IDS.iter().map(|&(n, id, _)| ("SEQ_ID", n, id));
    let m = mix::IDS.iter().map(|&(n, id)| ("MIX_PARAM", n, id));
    let l = seq::LIMITS.iter().map(|&(n, v)| ("SEQ_ID", n, v));
    p.chain(o).chain(s).chain(l).chain(m).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::param_meta::param_table;
    use std::collections::HashMap;

    fn names() -> HashMap<u32, String> {
        param_table().into_iter().map(|m| (m.id, m.name)).collect()
    }

    #[test]
    fn ids_name_the_parameters_they_point_at() {
        let names = names();
        for &(name, id, label) in param::IDS.iter().chain(seq::IDS) {
            assert_eq!(names.get(&id).map(String::as_str), Some(label), "{name} = {id}");
        }
    }

    #[test]
    fn offsets_land_on_eq_and_osc_fields() {
        let names = names();
        let at = |id: u32| names.get(&id).map(String::as_str);
        assert_eq!(at(500 + param::EQ_BAND_K_FILTER_TYPE), Some("Band 1 Filter Type"));
        assert_eq!(at(500 + 30 + param::EQ_BAND_K_FREQ_HZ), Some("Band 2 Frequency"));
        assert_eq!(at(500 + param::EQ_BAND_K_DET_MODE), Some("Band 1 Det Mode"));
        assert_eq!(at(500 + param::EQ_BAND_K_SHAPE), Some("Band 1 Transfer Shape"));
        assert_eq!(at(500 + param::EQ_BAND_K_HARM_SEMITONES), Some("Band 1 Harm Semitones"));
        assert_eq!(at(720 + param::EQ_MOD_K_MODE), Some("EQ Mod 1 Mode"));
        assert_eq!(at(720 + 8 + param::EQ_MOD_K_TARGET_PARAM), Some("EQ Mod 2 Target Param"));
        assert_eq!(at(param::OSC_SAMPLE_BASE + param::OSC_SAMPLE_STRIDE), Some("OSC B Sample Start"));
        assert_eq!(at(param::OSC_PANEL_BASE + param::OSC_PANEL_STRIDE), Some("OSC B Scan"));
        for &(name, k) in param::OFFSETS.iter().filter(|o| o.0.starts_with("EQ_BAND_K_")) {
            assert!(names.contains_key(&(500 + k)), "{name}");
        }
        for &(name, k) in param::OFFSETS.iter().filter(|o| o.0.starts_with("EQ_MOD_K_")) {
            assert!(names.contains_key(&(720 + k)), "{name}");
        }
    }

    #[test]
    fn ids_agree_with_the_engine_constants() {
        assert_eq!(seq::ARP_SLOT, crate::seqbank::ARP_SLOT_PARAM);
        assert_eq!(seq::CLIP_SLOT, crate::seqbank::CLIP_SLOT_PARAM);
        assert_eq!(seq::CLIP_TRIGGER_MODE, crate::seqbank::CLIP_TRIGGER_PARAM);
        assert_eq!(seq::CLIP_TRIG_OCTAVE, crate::seqbank::CLIP_TRIG_OCT_PARAM);
        assert_eq!(seq::ARP_TRIG_OCTAVE, crate::seqbank::ARP_TRIG_OCT_PARAM);
        assert_eq!(seq::CLIP_NOTE_BASE, crate::seqbank::CLIP_NOTE_BASE);
        assert_eq!(seq::CLIP_PLAY, param::PATTERN_PLAY);
        assert_eq!(seq::CLIP_NOTES as usize, crate::clip::CLIP_NOTES);
        assert_eq!(seq::CLIP_MAX_BARS * 16, crate::clip::CLIP_MAX_SIXTEENTHS as u32);
        assert_eq!(seq::CLIP_LANE_BASE, crate::seqbank::CLIP_LANE_BASE);
        assert_eq!(seq::CLIP_LANE_POINTS as usize, crate::clip::LANE_POINTS);
        assert_eq!(seq::CLIP_LANE_MACROS as usize, crate::clip::LANE_MACROS);
        assert_eq!(seq::CLIP_LANE_VALUE_MAX, crate::clip::LANE_VALUE_MAX as u32);
        assert_eq!(crate::clip::LANE_MACROS, crate::modulation::NUM_MACROS);
        assert_eq!(seq::SLOTS as usize, crate::seqbank::SLOTS);
        assert_eq!(seq::ARP_PAT_NOTES as usize, crate::arp::PAT_NOTES);
        assert_eq!(seq::ARP_PAT_STEPS as usize, crate::arp::PAT_STEPS);
        assert_eq!(seq::ARP_AUTO_LANES as usize, crate::arp::ARP_LANES);
        assert_eq!(seq::ARP_AUTO_STEP_MAX, crate::arp::LANE_STEP_MAX as u32);
        assert_eq!(seq::ARP_PAT_ROW_MAX as i32, crate::arp::PAT_ROW_MAX as i32);
        assert_eq!(
            seq::ARP_PAT_ROW_SPAN as i32,
            (crate::arp::PAT_ROW_MAX - crate::arp::PAT_ROW_MIN) as i32 + 1
        );
        assert_eq!(param::MOD_SLOT_OUTPUT_BASE, crate::modulation::MOD_SLOT_OUTPUT_BASE);
        let sc = crate::sidechain::SC_ID_BASE;
        assert_eq!(param::SC_EQ_SRC, sc + crate::sidechain::SC_EQ_SRC as u32);
        assert_eq!(param::SC_EQ_LISTEN, sc + crate::sidechain::SC_EQ_LISTEN as u32);
    }

    #[test]
    fn mixer_bases_are_mixer_parameters() {
        let names = names();
        for &(name, id) in mix::IDS {
            assert!(names.contains_key(&id), "{name}");
            assert!((crate::mixer::MIX_PARAM_BASE..=crate::mixer::MIX_PARAM_END).contains(&id), "{name}");
        }
        assert_eq!(names.get(&mix::MAIN_LEVEL).map(String::as_str), Some("Main Level"));
        assert_eq!(names.get(&mix::SUB_ROUTE).map(String::as_str), Some("SUB Route"));
    }

    #[test]
    fn exported_names_are_unique_per_group() {
        let all = exported();
        let mut keys: Vec<_> = all.iter().map(|e| (e.0, e.1)).collect();
        keys.sort();
        keys.dedup();
        assert_eq!(keys.len(), all.len());
    }
}
