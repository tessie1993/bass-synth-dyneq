// Ported from SoundCraft (MIT OR Apache-2.0), crates/engine/src/edit.rs, crates/engine/src/cmd/{edit.rs,clip.rs,clip_list.rs,room_tone.rs,auto_rename.rs}
//! Edit commands on placements: heal, trim, repeat, separate on grid, shift, strip silence,
//! room tone, clip gain, auto rename and the unused clip list.

use super::tracks::TimeEdit;
use super::tracks::TimeBoard;
use super::{ClipRef, Placement, Session, TrackKind, EPS, MAX_TRACKS, PPQN};

pub const MAX_REPEATS: usize = 999;
pub const MAX_GRID_SPLITS: usize = 10_000;

impl Session {
    fn same_content(&self, a: ClipRef, b: ClipRef) -> bool {
        if a == b {
            return true;
        }
        match (a, b) {
            (ClipRef::Midi(x), ClipRef::Midi(y)) => match (self.midi_clips.get(x as usize), self.midi_clips.get(y as usize)) {
                (Some(Some(p)), Some(Some(q))) => format!("{p:?}") == format!("{q:?}"),
                _ => false,
            },
            (ClipRef::Audio(x), ClipRef::Audio(y)) => match (self.audio_clips.get(x as usize), self.audio_clips.get(y as usize)) {
                (Some(Some(p)), Some(Some(q))) => format!("{p:?}") == format!("{q:?}"),
                _ => false,
            },
            _ => false,
        }
    }

    /// Joins neighbouring placements in [a, b) that continue the same material. Returns joins.
    pub fn heal(&mut self, track: usize, a: f64, b: f64) -> usize {
        if track >= MAX_TRACKS || !self.tracks[track].used || !a.is_finite() {
            return 0;
        }
        let (a, b) = if b.is_finite() && b > a { (a, b) } else { (a - 1.0, a + 1.0) };
        let mut healed = 0;
        let mut i = 0;
        loop {
            let ps = &self.tracks[track].placements;
            if i + 1 >= ps.len() {
                break;
            }
            let (p, q) = (ps[i], ps[i + 1]);
            let ok = q.start >= p.end() - EPS
                && p.end() >= a - EPS
                && q.start <= b + EPS
                && p.looped == q.looped
                && (q.offset - (p.offset + q.start - p.start)).abs() < 1e-6
                && self.same_content(p.clip, q.clip);
            if !ok {
                i += 1;
                continue;
            }
            let t = &mut self.tracks[track];
            t.placements[i].length = q.end() - p.start;
            t.placements.remove(i + 1);
            t.sort();
            if p.clip != q.clip {
                self.drop_clip_if_unused(q.clip);
            }
            if let ClipRef::Midi(ci) = p.clip {
                if let Some(Some(c)) = self.midi_clips.get_mut(ci as usize) {
                    let need = p.offset + (q.end() - p.start) + c.start_mark.max(0.0);
                    if !(p.looped || c.looped) && need > c.length {
                        c.length = need;
                        c.rev = c.rev.wrapping_add(1);
                    }
                }
            }
            healed += 1;
        }
        if healed > 0 {
            self.jump = true;
        }
        healed
    }

    /// Trims the start (`start`) or end of placements of `tracks` that cross `at` to `at`.
    pub fn trim_to_insertion(&mut self, tracks: &[usize], at: f64, start: bool) -> usize {
        let mut n = 0;
        for &t in tracks {
            if t >= MAX_TRACKS || !self.tracks[t].used {
                continue;
            }
            let tr = &mut self.tracks[t];
            for p in tr.placements.iter_mut().filter(|p| at > p.start + EPS && at < p.end() - EPS) {
                if start {
                    p.offset += at - p.start;
                    p.length = p.end() - at;
                    p.start = at;
                } else {
                    p.length = at - p.start;
                }
                n += 1;
            }
            tr.sort();
        }
        if n > 0 {
            self.jump = true;
        }
        n
    }

    /// Copies [a, b) of `tracks` `count` times right after it, replacing what lies there.
    pub fn repeat_range(&mut self, tracks: &[usize], a: f64, b: f64, count: usize) -> usize {
        if !(a.is_finite() && b.is_finite() && b > a) || count == 0 {
            return 0;
        }
        let tracks: Vec<usize> = tracks.iter().copied().filter(|&t| t < MAX_TRACKS && self.tracks[t].used).collect();
        if tracks.is_empty() {
            return 0;
        }
        let keep = std::mem::take(&mut self.time_board);
        self.copy_range(&tracks, a, b);
        let len = b - a;
        let count = count.min(MAX_REPEATS);
        for k in 1..=count {
            self.paste_board(&tracks, a + len * k as f64, false);
            self.automation_time_hook(&tracks, TimeEdit::Copy { a, b, to: a + len * k as f64 });
        }
        self.time_board = keep;
        count
    }

    /// Splits `tracks` at every multiple of `grid` in [a, b]. Returns the grid lines used.
    pub fn separate_on_grid(&mut self, tracks: &[usize], a: f64, b: f64, grid: f64) -> usize {
        if !(a.is_finite() && b.is_finite() && b > a && grid.is_finite() && grid >= 1.0) {
            return 0;
        }
        let first = (a / grid).ceil() as i64;
        let last = (b / grid).floor() as i64;
        if last < first || (last - first) as usize >= MAX_GRID_SPLITS {
            return 0;
        }
        for &t in tracks {
            if t >= MAX_TRACKS || !self.tracks[t].used {
                continue;
            }
            for k in first..=last {
                self.split_track_at(t, k as f64 * grid);
            }
        }
        self.jump = true;
        (last - first + 1) as usize
    }

    /// Moves placements (and those grouped with them) by `delta` ticks, replacing what they
    /// land on. Returns the placements moved.
    pub fn shift_placements(&mut self, ids: &[u32], delta: f64) -> usize {
        if !delta.is_finite() {
            return 0;
        }
        let ids = self.expand_groups(ids);
        let mut moving = Vec::new();
        for id in &ids {
            if let Some((t, p)) = self.placement(*id) {
                moving.push((t, p));
            }
        }
        if moving.is_empty() {
            return 0;
        }
        let lo = moving.iter().fold(f64::INFINITY, |m, (_, p)| m.min(p.start));
        let d = delta.max(-lo);
        for (t, p) in &moving {
            self.tracks[*t].placements.retain(|q| q.id != p.id);
        }
        for (t, p) in &moving {
            self.clear_range(*t, p.start + d, p.end() + d);
        }
        for (t, p) in &moving {
            let mut q = *p;
            q.start += d;
            self.tracks[*t].placements.push(q);
        }
        for t in 0..MAX_TRACKS {
            self.tracks[t].sort();
        }
        self.jump = true;
        moving.len()
    }
}

pub const MAX_FILL_PLACEMENTS: usize = 4096;
/// Ticks over which a written clip gain range ramps from and back to its surroundings.
pub const ENV_RAMP: f64 = 10.0;

fn board_cut(b: &TimeBoard, len: f64) -> TimeBoard {
    let rows = b
        .rows
        .iter()
        .map(|r| r.iter().filter(|(p, _)| p.start < len - EPS).map(|(p, c)| (Placement { length: p.length.min(len - p.start), ..*p }, c.clone())).collect())
        .collect();
    TimeBoard { len, rows, kinds: b.kinds.clone() }
}

impl Session {
    /// Pastes the time clipboard over and over from `a` to `b` (the last copy cut at `b`).
    /// Returns the copies pasted.
    pub fn repeat_to_fill(&mut self, tracks: &[usize], a: f64, b: f64) -> usize {
        let len = self.time_board.len;
        if !(a.is_finite() && b.is_finite() && b > a && len > 0.0) {
            return 0;
        }
        let tracks: Vec<usize> = tracks.iter().copied().filter(|&t| t < MAX_TRACKS && self.tracks[t].used).collect();
        let full = self.time_board.clone();
        let mut at = a.max(0.0);
        let mut n = 0;
        while at < b - EPS && n < MAX_REPEATS * 10 {
            if at + len > b + EPS {
                self.time_board = board_cut(&full, b - at);
            }
            self.paste_board(&tracks, at, false);
            at += len;
            n += 1;
        }
        self.time_board = full;
        n
    }

    /// Stretches or trims placements to cover [a, b), stopping at their neighbours and at the
    /// start of their material. Returns the placements changed.
    pub fn trim_to_fill(&mut self, ids: &[u32], a: f64, b: f64) -> usize {
        if !(a.is_finite() && b.is_finite() && b > a) {
            return 0;
        }
        let mut n = 0;
        for &id in ids {
            let Some((ti, p)) = self.placement(id) else { continue };
            let others = self.tracks[ti].placements.iter().filter(|q| q.id != id);
            let lo = others.clone().filter(|q| q.start < p.start).map(|q| q.end()).fold(f64::NEG_INFINITY, f64::max).min(p.start);
            let hi = others.filter(|q| q.start > p.start).map(|q| q.start).fold(f64::INFINITY, f64::min).max(p.end());
            let ns = a.max(lo).max(p.start - p.offset).max(0.0);
            let ne = b.min(hi);
            if ne <= ns + EPS {
                continue;
            }
            let q = Placement { start: ns, length: ne - ns, offset: p.offset + (ns - p.start), ..p };
            if let Some(x) = self.tracks[ti].placements.iter_mut().find(|x| x.id == id) {
                *x = q;
            }
            if let ClipRef::Midi(ci) = q.clip {
                if let Some(Some(c)) = self.midi_clips.get_mut(ci as usize) {
                    let need = q.offset + q.length + c.start_mark.max(0.0);
                    if !(q.looped || c.looped) && need > c.length {
                        c.length = need;
                        c.rev = c.rev.wrapping_add(1);
                    }
                }
            }
            self.tracks[ti].sort();
            n += 1;
        }
        if n > 0 {
            self.jump = true;
        }
        n
    }

    /// Removes the quiet stretches of an audio track's material in [a, b): what stays above
    /// `thr_db` (gaps under `min_gap` ticks do not split, kept regions padded by `pre` / `post`
    /// ticks). Returns the regions kept.
    pub fn strip_silence(&mut self, track: usize, a: f64, b: f64, thr_db: f32, min_gap: f64, pre: f64, post: f64) -> i32 {
        if track >= MAX_TRACKS || !self.tracks[track].used || self.tracks[track].kind != TrackKind::Audio || !(a.is_finite() && b.is_finite() && b > a) {
            return -1;
        }
        let bpm = if self.bpm > 0.0 { self.bpm } else { 120.0 };
        let tps = bpm / 60.0 * PPQN / self.sr as f64;
        let frames = (((b - a) / tps).ceil() as usize).min(super::pool::MAX_SAMPLE_FRAMES);
        let fr = |ticks: f64| if ticks.is_finite() { (ticks.max(0.0) / tps) as u64 } else { 0 };
        let mut scan = super::silence::SilenceScan::new(thr_db, fr(min_gap));
        let saved = self.tracks[track].play;
        {
            let Self { tracks, audio_clips, pool, .. } = self;
            let t = &mut tracks[track];
            let mut l = [0.0_f32; 512];
            let mut r = [0.0_f32; 512];
            let mut i = 0;
            while i < frames {
                let n = 512.min(frames - i);
                for k in 0..n {
                    let (x, y) = Self::render_audio(t, audio_clips, pool, a + (i + k) as f64 * tps, bpm, None);
                    l[k] = x;
                    r[k] = y;
                }
                scan.push(&[&l[..n], &r[..n]]);
                i += n;
            }
        }
        self.tracks[track].play = saved;
        let keep = scan.finish(fr(pre), fr(post));
        let mut at = a;
        for &(s, e) in &keep {
            let (s, e) = (a + s as f64 * tps, a + e as f64 * tps);
            if s > at + EPS {
                self.clear_range(track, at, s);
            }
            at = e;
        }
        if at < b - EPS {
            self.clear_range(track, at, b);
        }
        self.jump = true;
        keep.len() as i32
    }

    /// Fills the empty stretches of [a, b) on audio `track` with copies of placement `tone`
    /// (gaps shorter than `min_gap` ticks stay empty). Returns the placements made.
    pub fn room_tone_fill(&mut self, track: usize, tone: u32, a: f64, b: f64, min_gap: f64) -> i32 {
        let Some((_, tp)) = self.placement(tone) else { return -1 };
        if track >= MAX_TRACKS || !self.tracks[track].used || self.tracks[track].kind != TrackKind::Audio || !matches!(tp.clip, ClipRef::Audio(_)) {
            return -1;
        }
        if !(a.is_finite() && b.is_finite() && b > a) || tp.length < 1.0 {
            return 0;
        }
        let min_gap = if min_gap.is_finite() { min_gap.max(0.0) } else { 0.0 };
        let mut gaps = Vec::new();
        let mut at = a.max(0.0);
        for p in &self.tracks[track].placements {
            if p.end() <= at + EPS {
                continue;
            }
            if p.start >= b {
                break;
            }
            if p.start > at + EPS {
                gaps.push((at, p.start.min(b)));
            }
            at = at.max(p.end());
        }
        if at < b - EPS {
            gaps.push((at, b));
        }
        let mut n = 0;
        for (s, e) in gaps {
            if e - s < min_gap.max(EPS) {
                continue;
            }
            let mut x = s;
            while x < e - EPS && (n as usize) < MAX_FILL_PLACEMENTS {
                let len = tp.length.min(e - x);
                if self.push_placement(track, Placement { id: 0, start: x, length: len, ..tp }) < 0 {
                    return n;
                }
                x += len;
                n += 1;
            }
        }
        n
    }

    fn audio_of(&self, id: u32) -> Option<usize> {
        match self.placement(id)?.1.clip {
            ClipRef::Audio(c) if matches!(self.audio_clips.get(c as usize), Some(Some(_))) => Some(c as usize),
            _ => None,
        }
    }

    /// Changes the gain of the audio clips of placements `ids` by `db`. Returns the clips changed.
    pub fn clip_gain_nudge(&mut self, ids: &[u32], db: f32) -> usize {
        if !db.is_finite() {
            return 0;
        }
        let mut cs: Vec<usize> = ids.iter().filter_map(|&id| self.audio_of(id)).collect();
        cs.sort_unstable();
        cs.dedup();
        let k = 10f32.powf(db / 20.0);
        for &c in &cs {
            if let Some(cl) = self.audio_clip_mut(c) {
                cl.gain = (cl.gain * k).clamp(0.0, 4.0);
            }
        }
        cs.len()
    }

    /// Resets gain and gain envelope of the audio clips of placements `ids`.
    pub fn clip_gain_clear(&mut self, ids: &[u32]) -> usize {
        let cs: Vec<usize> = ids.iter().filter_map(|&id| self.audio_of(id)).collect();
        for &c in &cs {
            if let Some(cl) = self.audio_clip_mut(c) {
                cl.gain = 1.0;
                cl.env.clear();
            }
        }
        cs.len()
    }

    /// Copies gain and gain envelope of audio clip `src` to audio clip `dst`.
    pub fn clip_gain_copy(&mut self, src: usize, dst: usize) -> bool {
        let Some(Some(s)) = self.audio_clips.get(src) else { return false };
        let (g, env) = (s.gain, s.env.clone());
        let Some(d) = self.audio_clip_mut(dst) else { return false };
        d.gain = g;
        d.env = env;
        true
    }

    /// Writes gain `g` over clip ticks [a, b) of an audio clip's envelope, ramping from and back
    /// to the envelope around it.
    pub fn clip_env_write(&mut self, clip: usize, a: f64, b: f64, g: f32) -> bool {
        if !(a.is_finite() && b.is_finite() && b > a && g.is_finite()) {
            return false;
        }
        let Some(c) = self.audio_clip_mut(clip) else { return false };
        let g = g.clamp(0.0, 4.0);
        let (a, b) = (a.max(0.0), b.max(0.0));
        let (ra, rb) = ((a - ENV_RAMP).max(0.0), b + ENV_RAMP);
        let (va, vb) = (c.env_gain(ra), c.env_gain(rb));
        c.env.retain(|p| p.0 < ra - EPS || p.0 > rb + EPS);
        let mut add = vec![(b, g), (rb, vb)];
        if ra < a - EPS {
            add.push((ra, va));
        }
        add.push((a, g));
        c.env.extend(add);
        c.env.sort_by(|x, y| x.0.total_cmp(&y.0));
        c.env.truncate(super::clips::MAX_ENV_POINTS);
        true
    }

    /// Names the MIDI clips of placements `ids` in time order: `name` and a number from `first`,
    /// `zeros` digits wide. Returns the clips named.
    pub fn clip_auto_rename(&mut self, ids: &[u32], name: &str, first: u32, zeros: u32) -> usize {
        let name = name.trim();
        if name.is_empty() {
            return 0;
        }
        let mut ps: Vec<(usize, Placement)> = ids.iter().filter_map(|&id| self.placement(id)).collect();
        ps.sort_by(|x, y| x.1.start.total_cmp(&y.1.start).then(x.0.cmp(&y.0)));
        let mut seen = Vec::new();
        let mut k = first;
        for (_, p) in ps {
            let ClipRef::Midi(c) = p.clip else { continue };
            if seen.contains(&c) {
                continue;
            }
            seen.push(c);
            let w = zeros.min(8) as usize;
            let s = format!("{name} {k:0w$}");
            if let Some(cl) = self.midi_clip_mut(c as usize) {
                cl.name = super::clips::clip_name(&s);
                cl.rev = cl.rev.wrapping_add(1);
                k = k.saturating_add(1);
            }
        }
        seen.len()
    }

    /// Clips no placement or take lane uses, as (kind 0 MIDI / 1 audio, id).
    pub fn clips_unused(&self) -> Vec<(u8, u32)> {
        let mut out = Vec::new();
        for (i, c) in self.midi_clips.iter().enumerate() {
            if c.is_some() && !self.clip_referenced(ClipRef::Midi(i as u32)) {
                out.push((0, i as u32));
            }
        }
        for (i, c) in self.audio_clips.iter().enumerate() {
            if c.is_some() && !self.clip_referenced(ClipRef::Audio(i as u32)) {
                out.push((1, i as u32));
            }
        }
        out
    }

    /// Frees a clip no placement or take lane uses.
    pub fn clip_clear_unused(&mut self, kind: u8, id: u32) -> bool {
        self.drop_clip_if_unused(if kind == 0 { ClipRef::Midi(id) } else { ClipRef::Audio(id) })
    }
}
