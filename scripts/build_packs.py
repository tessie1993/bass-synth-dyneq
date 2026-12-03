#!/usr/bin/env python3
"""
Builds the content packs under docs/packs from CC0 sources and original synthesis.

  python3 -I scripts/build_packs.py --akwf <AKWF-FREE checkout> --vcsl <dir of VCSL wavs>

AKWF (Adventure Kid Waveforms, CC0): https://github.com/KristofferKarlAxelEkstrand/AKWF-FREE
VCSL (Versilian Community Sample Library, CC0): https://github.com/sgossner/VCSL
Everything else is synthesised here and dedicated to the public domain (CC0).
Needs numpy and ffmpeg. Item ids are stable: never renumber, only append.
"""

import argparse
import json
import pathlib
import shutil
import subprocess
import wave

import numpy as np

ROOT = pathlib.Path(__file__).resolve().parent.parent
OUT = ROOT / "docs" / "packs"
SR = 32000
TAU = 2 * np.pi
C2 = 65.40639
CC0_URL = "https://creativecommons.org/publicdomain/zero/1.0/"
AKWF_URL = "https://github.com/KristofferKarlAxelEkstrand/AKWF-FREE"
VCSL_URL = "https://github.com/sgossner/VCSL"
WT_FRAMES = 16
WT_LEN = 512


def write_wav(path, x, sr):
    pcm = np.clip(np.round(np.asarray(x, dtype=np.float64) * 32767.0), -32768, 32767).astype("<i2")
    path.parent.mkdir(parents=True, exist_ok=True)
    with wave.open(str(path), "wb") as w:
        w.setnchannels(1)
        w.setsampwidth(2)
        w.setframerate(sr)
        w.writeframes(pcm.tobytes())
    return len(pcm)


def read_wav16(path):
    with wave.open(str(path), "rb") as w:
        if w.getsampwidth() != 2:
            raise ValueError(f"{path}: expected 16-bit")
        raw = np.frombuffer(w.readframes(w.getnframes()), dtype="<i2").astype(np.float64) / 32768.0
        if w.getnchannels() > 1:
            raw = raw.reshape(-1, w.getnchannels()).mean(axis=1)
    return raw


def norm(x, peak=0.97):
    m = np.max(np.abs(x))
    return x * (peak / m) if m > 1e-9 else x


def fade(x, fin=0.002, fout=0.02, sr=SR):
    x = np.array(x, dtype=np.float64)
    a = max(1, int(fin * sr))
    b = max(1, int(fout * sr))
    x[:a] *= np.linspace(0.0, 1.0, a)
    x[-b:] *= np.linspace(1.0, 0.0, b)
    return x


# ---------------------------------------------------------------- wavetables

def load_cycle(path):
    x = read_wav16(path)
    x = x - x.mean()
    spec = np.fft.rfft(x)
    keep = WT_LEN // 2
    out = np.zeros(keep + 1, dtype=complex)
    n = min(keep, len(spec))
    out[:n] = spec[:n]
    out[0] = 0
    # Rotate so the fundamental starts like a sine: frames of one table then morph coherently
    if abs(out[1]) > 1e-6 * np.sum(np.abs(out)):
        phi = np.angle(out[1]) + np.pi / 2
        out *= np.exp(-1j * np.arange(keep + 1) * phi)
    y = np.fft.irfft(out, WT_LEN)
    mags = np.abs(out[1:])
    centroid = float(np.sum(mags * np.arange(1, keep + 1)) / max(1e-9, np.sum(mags)))
    return norm(y, 0.95), centroid


def table_chunks(files, tables):
    n = len(files)
    for t in range(tables):
        lo = round(t * n / tables)
        hi = max(lo + 1, round((t + 1) * n / tables))
        chunk = files[lo:hi]
        idx = [min(len(chunk) - 1, int(i * len(chunk) / WT_FRAMES)) for i in range(WT_FRAMES)]
        yield [chunk[i] for i in idx]


WT_PACKS = [
    (1, "akwf-analog", "AKWF Analog", [
        ("Saw", "Saw", "AKWF_bw_saw", 3), ("Saw", "Bright Saw", "AKWF_bw_sawbright", 1),
        ("Saw", "Gap Saw", "AKWF_bw_sawgap", 3), ("Saw", "Round Saw", "AKWF_bw_sawrounded", 3),
        ("Square", "Square", "AKWF_bw_squ", 6), ("Square", "Round Square", "AKWF_bw_squrounded", 3),
        ("Sine & Tri", "Sine", "AKWF_bw_sin", 1), ("Sine & Tri", "Triangle", "AKWF_bw_tri", 2),
        ("Sine & Tri", "Perfect", "AKWF_bw_perfectwaves", 1), ("Blended", "Blend", "AKWF_bw_blended", 5),
    ]),
    (2, "akwf-digital", "AKWF Digital", [
        *[("Mixed", f"Mix {i:02d}", f"AKWF_{i:04d}", 2) for i in range(1, 21)],
        ("Chip", "Chip", "AKWF_oscchip", 6), ("Hand Drawn", "Drawn", "AKWF_hdrawn", 3),
        ("Linear", "Linear", "AKWF_linear", 4), ("Raw", "Raw", "AKWF_raw", 2),
        ("Harmonic", "Symmetric", "AKWF_symetric", 1), ("Harmonic", "Sine Harmonics", "AKWF_sinharm", 1),
        ("Harmonic", "Overtone", "AKWF_overtone", 3), ("Harmonic", "Pluck Algo", "AKWF_pluckalgo", 1),
        ("Stereo Set", "Wide", "AKWF_stereo", 6),
    ]),
    (3, "akwf-vocal", "AKWF Vocal & Acoustic", [
        ("Voice", "Voice", "AKWF_hvoice", 7), ("Organ", "Organ", "AKWF_eorgan", 8),
        ("Winds", "Alto Sax", "AKWF_altosax", 2), ("Winds", "Clarinet", "AKWF_clarinett", 2),
        ("Winds", "Flute", "AKWF_flute", 1), ("Winds", "Oboe", "AKWF_oboe", 1),
        ("Strings", "Cello", "AKWF_cello", 1), ("Strings", "Violin", "AKWF_violin", 1),
        ("Strings", "String Box", "AKWF_stringbox", 1), ("Strings", "Theremin", "AKWF_theremin", 2),
        ("Keys", "E-Piano", "AKWF_epiano", 4), ("Keys", "Piano", "AKWF_piano", 2),
        ("Keys", "Clavinet", "AKWF_clavinet", 2),
        ("Bass & Guitar", "Acoustic Guitar", "AKWF_aguitar", 2), ("Bass & Guitar", "Electric Guitar", "AKWF_eguitar", 1),
        ("Bass & Guitar", "Electric Bass", "AKWF_ebass", 4), ("Bass & Guitar", "Double Bass", "AKWF_dbass", 4),
        ("Voice", "Birds", "AKWF_birds", 1),
    ]),
    (4, "akwf-fm-harsh", "AKWF FM & Harsh", [
        ("FM", "FM", "AKWF_fmsynth", 8), ("Distorted", "Distorted", "AKWF_distorted", 3),
        ("Bit Reduced", "Bitcrush", "AKWF_bitreduced", 4), ("Granular", "Granular", "AKWF_granular", 3),
        ("Snippets", "Snippet", "AKWF_snippets", 3), ("C604", "C604", "AKWF_c604", 2),
    ]),
]


def build_wavetable_packs(akwf):
    packs = []
    for num, slug, title, groups in WT_PACKS:
        items = []
        idx = 0
        for cat, label, folder, tables in groups:
            files = sorted((akwf / "AKWF" / folder).glob("*.wav"))
            if not files:
                raise FileNotFoundError(folder)
            for t, chunk in enumerate(table_chunks(files, tables)):
                idx += 1
                frames = sorted((load_cycle(f) for f in chunk), key=lambda fc: fc[1])
                data = np.concatenate([f for f, _ in frames])
                name = label if tables == 1 else f"{label} {t + 1}"
                fname = f"{idx:03d}-{name.lower().replace(' ', '-').replace('&', 'and')}.wav"
                write_wav(OUT / slug / fname, data, 44100)
                items.append({
                    "id": num * 1000 + idx, "name": name, "category": cat, "file": fname,
                    "frames": WT_FRAMES, "frameLength": WT_LEN, "root": None, "loop": True,
                    "from": f"AKWF/{folder}/{chunk[0].name} .. {chunk[-1].name}",
                })
        packs.append(finish_pack(num, slug, title, "wavetable", items, "CC0-1.0", AKWF_URL,
                                 "Adventure Kid Waveforms by Kristoffer Ekstrand; single cycles resampled to 512 samples and grouped into 16-frame tables"))
    return packs


# ---------------------------------------------------------------- synthesis helpers

def t_axis(seconds):
    return np.arange(int(seconds * SR)) / SR


def phase_of(freq):
    return TAU * np.cumsum(freq) / SR


def fft_filter(x, shape):
    spec = np.fft.rfft(x)
    f = np.fft.rfftfreq(len(x), 1 / SR)
    return np.fft.irfft(spec * shape(f), len(x))


def lowpass(x, fc, order=2):
    return fft_filter(x, lambda f: 1.0 / np.sqrt(1.0 + (f / fc) ** (2 * order)))


def highpass(x, fc, order=2):
    return fft_filter(x, lambda f: 1.0 / np.sqrt(1.0 + (fc / np.maximum(f, 1e-3)) ** (2 * order)))


def bandpass(x, fc, q=2.0):
    return fft_filter(x, lambda f: 1.0 / np.sqrt(1.0 + (q * (f / fc - fc / np.maximum(f, 1e-3))) ** 2))


def svf_sweep(x, cutoff, res):
    """Time-varying resonant low-pass (TPT state variable filter)."""
    y = np.zeros(len(x))
    ic1 = ic2 = 0.0
    k = 2.0 - 2.0 * res
    g_all = np.tan(np.pi * np.clip(cutoff, 20.0, SR * 0.45) / SR)
    for i in range(len(x)):
        g = g_all[i]
        a1 = 1.0 / (1.0 + g * (g + k))
        a2 = g * a1
        a3 = g * a2
        v3 = x[i] - ic2
        v1 = a1 * ic1 + a2 * v3
        v2 = ic2 + a2 * ic1 + a3 * v3
        ic1 = 2.0 * v1 - ic1
        ic2 = 2.0 * v2 - ic2
        y[i] = v2
    return y


def saw(freq_hz, n, phase0=0.0, harmonics=None):
    """Band-limited additive saw."""
    t = np.arange(n) / SR
    top = harmonics or int((SR * 0.45) / freq_hz)
    y = np.zeros(n)
    for h in range(1, top + 1):
        y += np.sin(TAU * freq_hz * h * t + phase0 * h) / h
    return y * (2 / np.pi)


def square(freq_hz, n, width=0.5):
    t = np.arange(n) / SR
    top = int((SR * 0.45) / freq_hz)
    y = np.zeros(n)
    for h in range(1, top + 1):
        y += np.sin(np.pi * h * width) * np.cos(TAU * freq_hz * h * (t - 0.25 / freq_hz)) / h
    return y * (4 / np.pi)


def kick(seconds, f_start, f_end, drop, decay, click=0.0, drive=1.0, rng=None):
    t = t_axis(seconds)
    freq = f_end + (f_start - f_end) * np.exp(-t / drop)
    y = np.sin(phase_of(freq)) * np.exp(-t / decay)
    if click > 0 and rng is not None:
        y += click * highpass(rng.standard_normal(len(t)), 1500) * np.exp(-t / 0.004)
    return np.tanh(y * drive)


def synth_sub_pack(rng):
    f0 = C2
    items = []

    def add(name, cat, x, tonal=True, loop=False, fout=0.02):
        items.append((name, cat, fade(norm(x), 0.001, fout), 36 if tonal else None, loop, tonal))

    add("808 Long", "808", kick(2.4, f0 * 3.0, f0, 0.018, 0.75, drive=1.4), fout=0.1)
    add("808 Short", "808", kick(0.8, f0 * 3.0, f0, 0.016, 0.2, drive=1.4), fout=0.05)
    add("808 Punch", "808", kick(1.6, f0 * 6.0, f0, 0.012, 0.45, click=0.5, drive=1.8, rng=rng), fout=0.08)
    add("808 Dist", "808", lowpass(np.tanh(kick(1.8, f0 * 3.5, f0, 0.02, 0.6) * 6.0), 2200), fout=0.08)
    t = t_axis(1.8)
    fuzz = np.sin(phase_of(f0 + f0 * 2.5 * np.exp(-t / 0.02)))
    add("808 Fuzz", "808", lowpass(np.clip(fuzz * 5.0, -1, 1), 1400) * np.exp(-t / 0.55), fout=0.08)
    t = t_axis(2.0)
    add("808 Dive", "808", np.tanh(np.sin(phase_of(f0 * (1.0 + 1.0 * np.exp(-t / 0.35)))) * np.exp(-t / 0.7) * 1.6), fout=0.1)
    t = t_axis(2.0)
    growl = np.sin(phase_of(np.full(len(t), f0)) + 1.6 * np.exp(-t / 0.5) * np.sin(phase_of(np.full(len(t), f0 * 2))))
    add("808 Growl", "808", np.tanh(growl * 1.5) * np.exp(-t / 0.7), fout=0.1)

    cyc = 64
    n = int(round(cyc * SR / f0))
    tt = np.arange(n) / n * cyc * TAU
    items.append(("Sub Sine", "Sub", 0.95 * np.sin(tt), 36, True, True))
    tri = sum(((-1) ** k) * np.sin((2 * k + 1) * tt) / (2 * k + 1) ** 2 for k in range(12)) * (8 / np.pi ** 2)
    items.append(("Sub Triangle", "Sub", 0.95 * tri, 36, True, True))
    items.append(("Sub Octaves", "Sub", norm(np.sin(tt) + 0.5 * np.sin(2 * tt) + 0.12 * np.sin(3 * tt)), 36, True, True))
    items.append(("Sub Warm", "Sub", norm(np.tanh(1.8 * np.sin(tt) + 0.3 * np.sin(2 * tt + 0.4))), 36, True, True))

    t = t_axis(0.35)
    add("Sub Thump", "Sub", np.sin(phase_of(f0 * (1 + 0.6 * np.exp(-t / 0.01)))) * np.exp(-t / 0.07), fout=0.03)
    t = t_axis(0.9)
    add("Sub Pluck", "Sub", (np.sin(TAU * f0 * t) + 0.5 * np.exp(-t / 0.05) * np.sin(TAU * 2 * f0 * t)) * np.exp(-t / 0.22), fout=0.05)

    add("Kick Deep", "Kick", kick(0.6, 220, 46, 0.03, 0.16, click=0.3, drive=1.6, rng=rng), tonal=False, fout=0.04)
    add("Kick Hard", "Kick", kick(0.45, 400, 52, 0.02, 0.11, click=0.9, drive=3.0, rng=rng), tonal=False, fout=0.03)
    add("Kick Soft", "Kick", kick(0.5, 140, 50, 0.04, 0.13, drive=1.0), tonal=False, fout=0.04)
    add("Kick Boom", "Kick", kick(1.3, 160, 40, 0.05, 0.4, click=0.2, drive=1.3, rng=rng), tonal=False, fout=0.08)
    return items


def synth_hits_pack(rng):
    f0 = C2
    items = []

    def add(name, cat, x, fout=0.03):
        items.append((name, cat, fade(norm(x), 0.001, fout), 36, False, True))

    n = int(0.9 * SR)
    t = np.arange(n) / SR
    add("Saw Stab", "Stab", svf_sweep(saw(f0, n), 180 + 5000 * np.exp(-t / 0.09), 0.25) * np.exp(-t / 0.3))
    reese = saw(f0 * 0.994, n) + saw(f0 * 1.006, n, 1.3) + 0.6 * saw(f0 * 2.004, n, 0.7)
    add("Reese Stab", "Stab", svf_sweep(reese, 300 + 1800 * np.exp(-t / 0.2), 0.35) * np.exp(-t / 0.42))
    add("Acid Stab", "Stab", np.tanh(2.2 * svf_sweep(saw(f0, n), 120 + 3800 * np.exp(-t / 0.06), 0.9)) * np.exp(-t / 0.25))
    add("Acid Square", "Stab", np.tanh(2.0 * svf_sweep(square(f0, n), 150 + 2600 * np.exp(-t / 0.1), 0.86)) * np.exp(-t / 0.3))
    hoover = sum(saw(f0 * r, n, i * 0.9) for i, r in enumerate((0.5, 0.993, 1.0, 1.008, 2.01)))
    add("Hoover Stab", "Stab", lowpass(hoover, 3200) * np.minimum(1.0, t / 0.01) * np.exp(-t / 0.4))
    add("Pulse Bass", "Stab", svf_sweep(square(f0, n, 0.22), 250 + 3000 * np.exp(-t / 0.12), 0.3) * np.exp(-t / 0.35))

    car = TAU * f0 * t
    add("FM Pluck", "Pluck", np.sin(car + 3.5 * np.exp(-t / 0.06) * np.sin(2 * car)) * np.exp(-t / 0.28))
    add("FM Growl", "Pluck", np.tanh(1.5 * np.sin(car + (1.0 + 2.5 * np.exp(-t / 0.3)) * np.sin(0.5 * car) + 1.2 * np.sin(3 * car) * np.exp(-t / 0.15))) * np.exp(-t / 0.4))
    add("Rubber Bass", "Pluck", np.sin(car + 1.2 * np.exp(-t / 0.03) * np.sin(car)) * np.exp(-t / 0.2))
    add("Donk", "Pluck", np.sin(car + 4.0 * np.exp(-t / 0.045) * np.sin(3.0 * car)) * np.exp(-t / 0.16))
    add("Square Pluck", "Pluck", lowpass(square(f0, n), 1800) * np.exp(-t / 0.14))
    organ = sum(a * np.sin(h * car) for h, a in ((1, 1.0), (2, 0.7), (3, 0.5), (4, 0.25), (6, 0.2), (8, 0.12)))
    add("Organ Bass", "Pluck", organ * (0.6 + 0.4 * np.exp(-t / 0.05)) * np.exp(-t / 0.6))
    wob = svf_sweep(saw(f0, n) + saw(f0 * 1.01, n, 2.0), 250 + 1500 * (0.5 - 0.5 * np.cos(TAU * 6.0 * t)), 0.6)
    add("Wobble Hit", "Motion", np.tanh(wob * 1.4) * np.exp(-t / 0.5))
    v1 = 300 + 500 * np.exp(-t / 0.12)
    talk = svf_sweep(saw(f0, n), v1, 0.88) + 0.6 * svf_sweep(saw(f0, n), 900 + 1400 * np.exp(-t / 0.18), 0.88)
    add("Talk Hit", "Motion", np.tanh(talk * 1.2) * np.exp(-t / 0.38))
    noise_pluck = np.sin(car) * np.exp(-t / 0.3) + 0.35 * bandpass(rng.standard_normal(n), 2500, 1.2) * np.exp(-t / 0.02)
    add("Slap Sub", "Pluck", noise_pluck)
    return items


def synth_texture_pack(rng):
    items = []

    def add(name, cat, x, loop=False, fin=0.001, fout=0.03):
        y = norm(x)
        items.append((name, cat, y if loop else fade(y, fin, fout), None, loop, False))

    def loopable(x, xf=0.08):
        k = int(xf * SR)
        w = np.linspace(0.0, 1.0, k)
        body = x[k:].copy()
        body[-k:] = body[-k:] * np.sqrt(1 - w) + x[:k] * np.sqrt(w)
        return body

    n = int(0.5 * SR)
    t = np.arange(n) / SR
    white = rng.standard_normal(n)
    add("Noise Burst", "Hit", white * np.exp(-t / 0.05))
    add("Noise Snap", "Hit", highpass(white, 3000) * np.exp(-t / 0.012))
    add("Dark Thud", "Hit", lowpass(white, 220, 3) * np.exp(-t / 0.08))
    add("Click", "Hit", (highpass(white, 5000) * np.exp(-t / 0.002) + np.sin(TAU * 1800 * t) * np.exp(-t / 0.003))[: int(0.08 * SR)], fout=0.01)
    add("Zap", "Hit", np.sin(phase_of(60 + 6000 * np.exp(-t / 0.025))) * np.exp(-t / 0.09))
    add("Laser", "Hit", np.sin(phase_of(200 + 3000 * np.exp(-t / 0.08)) + 2.0 * np.sin(TAU * 90 * t)) * np.exp(-t / 0.16))
    metal = sum(np.sin(TAU * f * t + i) * np.exp(-t / (0.25 / (1 + i * 0.3))) for i, f in enumerate((211, 347, 523, 811, 1307, 2113, 3301)))
    add("Metal Hit", "Hit", metal, fout=0.05)
    add("Glitch", "Hit", np.sign(np.sin(phase_of(np.repeat(rng.uniform(80, 5000, 25), n // 25 + 1)[:n]))) * np.exp(-t / 0.2))

    n = int(1.6 * SR)
    t = np.arange(n) / SR
    white = rng.standard_normal(n)
    boom = np.sin(phase_of(38 + 60 * np.exp(-t / 0.06))) * np.exp(-t / 0.5) + 0.5 * lowpass(white, 900) * np.exp(-t / 0.18)
    add("Impact", "FX", np.tanh(boom * 1.6), fout=0.15)
    add("Air Riser", "FX", svf_sweep(white, 200 * (40.0 ** (t / t[-1])), 0.55) * (t / t[-1]) ** 2, fin=0.05, fout=0.01)
    add("Down Sweep", "FX", svf_sweep(white, 9000 * (0.02 ** (t / t[-1])), 0.6) * np.exp(-t / 0.7), fout=0.2)

    n = int(2.0 * SR)
    white = rng.standard_normal(n)
    pink = fft_filter(white, lambda f: 1.0 / np.sqrt(np.maximum(f, 20.0)))
    add("Pink Noise", "Loop", loopable(pink), loop=True)
    add("Tape Hiss", "Loop", loopable(highpass(white, 4000) * 0.6 + 0.3 * pink / np.max(np.abs(pink))), loop=True)
    crackle = np.zeros(n)
    for pos in rng.integers(0, n - 200, 90):
        k = int(rng.integers(8, 120))
        crackle[pos:pos + k] += rng.uniform(-1, 1) * np.exp(-np.arange(k) / (k / 4)) * rng.choice([1.0, 0.4, 0.2])
    add("Vinyl Crackle", "Loop", loopable(highpass(crackle, 800) + 0.02 * white), loop=True)
    hold = np.repeat(rng.uniform(-1, 1, n // 40 + 1), 40)[:n]
    add("Digital Noise", "Loop", loopable(hold), loop=True)
    rumble = lowpass(white, 90, 3)
    add("Sub Rumble", "Loop", loopable(rumble, 0.2), loop=True)
    return items


# ---------------------------------------------------------------- VCSL

VCSL_ITEMS = [
    ("Bass Drum Soft", "Kick", "BDrumNew_hit_v5_rr1_Sum", 1.2), ("Bass Drum Hard", "Kick", "BDrumNew_hit_v7_rr1_Sum", 1.4),
    ("Concert Bass Drum", "Kick", "bassdrum_hit_ff", 2.0),
    ("Snare Hit", "Snare", "Snare2_HitSN_v7_rr1_Mid", 0.9), ("Snare Hard", "Snare", "Snare2_HitSN_v9_rr1_Mid", 0.9),
    ("Snare Off", "Snare", "Snare2_HitNS_v6_rr1_Mid", 0.8), ("Stick", "Snare", "Snare2_stick_v1_rr1_Mid", 0.4),
    ("Clap 1", "Clap", "Clap_rr1", 0.6), ("Clap 2", "Clap", "Clap_rr2", 0.6), ("Solo Clap", "Clap", "SoloClap_vl4", 0.5),
    ("Hat Closed", "Hat", "HiHat_HitC_v4_rr1_Mid", 0.4), ("Hat Open", "Hat", "HiHat_HitO_rr1_Mid", 1.6),
    ("Hat Pedal", "Hat", "HiHat_Close_rr1_Mid", 0.4),
    ("Cowbell", "Perc", "Cowbell1_Hit_v4_rr1_Mid", 0.8), ("Cowbell Muted", "Perc", "Cowbell2_Muted_v3_rr1_Mid", 0.5),
    ("Claves", "Perc", "Claves1_Hit_v3_rr1_Mid", 0.4), ("Woodblock", "Perc", "wood_click_ff", 0.4),
    ("Shaker Slap", "Perc", "Mid_Shaker_Slap_rr1", 0.4), ("Shaker", "Perc", "Mid_ShakerDouble_Down_rr1", 0.4),
    ("Tambourine", "Perc", "Tamb1_Hit_v2_rr1_Mid", 0.8),
    ("Cajon Bass", "Hand Drum", "Cajon_hit1_fff_rr1", 0.8), ("Cajon Mid", "Hand Drum", "Cajon_hit2_f_rr1", 0.6),
    ("Cajon Slap", "Hand Drum", "Cajon_hit3_f_rr1", 0.6),
    ("Tom High", "Tom", "TomH_HitM_v4_rr1_Mid", 1.0), ("Tom Low", "Tom", "TomL_HitM_v4_rr1_Mid", 1.2),
    ("Darbuka Dum", "Hand Drum", "Darbuka_1_hit_vl2_rr1", 0.8), ("Darbuka Tek", "Hand Drum", "Darbuka_3_hit_vl2_rr1", 0.5),
    ("Conga", "Hand Drum", "Conga_HitN_v3_rr1_Sum", 0.8), ("Tumba", "Hand Drum", "Tumba_HitN_v4_rr1_Sum", 0.9),
    ("Quinto", "Hand Drum", "Quinto_HitN_v3_rr1_Sum", 0.7), ("Frame Drum", "Hand Drum", "HDrumL_Hit_v3_rr1_Sum", 1.4),
    ("Log Drum Low", "Tonal", "LogDrumLo_MedM_v3_rr1_Sum", 0.9, 45), ("Log Drum High", "Tonal", "LogDrumHi_MedM_v3_rr1_Sum", 0.9, 51),
    ("Timpani Low", "Tonal", "Timpani1_Hit_v4_rr1_Sum", 2.2, 42), ("Timpani Mid", "Tonal", "Timpani3_Hit_v4_rr1_Sum", 2.2, 50),
    ("FM Clav Bass Low", "Tonal", "Clavisynth_C0_vl3", 2.0, 36), ("FM Clav Bass", "Tonal", "Clavisynth_C1_vl3", 2.0, 48),
    ("FM Clav Bass High", "Tonal", "Clavisynth_C2_vl3", 1.6, 60), ("FM Clav Bass Soft", "Tonal", "Clavisynth_C1_vl1", 1.6, 48),
    ("Didgeridoo Short", "Tonal", "Didgeridoo1_Short1_Main_rr2", 1.2, 52), ("Didgeridoo Drone", "Tonal", "Didgeridoo1_Sus2_Main", 2.6, 37),
    ("Didgeridoo Bark", "Tonal", "Didgeridoo1_Bark1_Main_rr3", 1.2),
    ("Anvil", "Metal", "Anvil_Hit1_v3_rr1_Mid", 1.2), ("Brake Drum", "Metal", "BrakeDrum1_Hammer_v3_rr1_Mid", 1.2),
    ("Gong Scrape", "Metal", "gong_scrape_mf", 2.6), ("Slapstick", "Perc", "slapstick_rr1", 0.5),
    ("Vibraslap", "Perc", "vibraslap_rr1", 1.6),
]


def decode_mono(path, sr=SR):
    raw = subprocess.run(
        ["ffmpeg", "-v", "error", "-nostdin", "-i", str(path), "-ac", "1", "-ar", str(sr), "-f", "f32le", "-"],
        check=True, capture_output=True,
    ).stdout
    return np.frombuffer(raw, dtype="<f4").astype(np.float64)


def trim(x, max_seconds, sr=SR):
    peak = np.max(np.abs(x))
    loud = np.nonzero(np.abs(x) > peak * 10 ** (-46 / 20))[0]
    start = max(0, loud[0] - int(0.001 * sr))
    x = x[start:]
    env = np.maximum.accumulate(np.abs(x)[::-1])[::-1]
    quiet = np.nonzero(env < peak * 10 ** (-54 / 20))[0]
    end = min(len(x), quiet[0] if len(quiet) else len(x), int(max_seconds * sr))
    x = x[: max(end, int(0.05 * sr))]
    return fade(norm(x), 0.0005, min(0.25, 0.3 * len(x) / sr), sr)


def build_vcsl(vcsl_dir, index):
    """Roots of the tonal items were measured from the strongest low partial of each recording."""
    out = []
    for name, cat, stem, max_s, *root in VCSL_ITEMS:
        x = trim(highpass(decode_mono(vcsl_dir / f"{stem}.wav"), 25.0), max_s)
        r = root[0] if root else None
        out.append((name, cat, x, r, False, r is not None, index.get(stem, stem + ".wav")))
    return out


# ---------------------------------------------------------------- loops

def place(buf, x, at, gain=1.0):
    """Tails that run past the end wrap to the start so the loop is seamless."""
    i = int(at * SR)
    k = min(len(x), len(buf) - i)
    if k > 0:
        buf[i:i + k] += x[:k] * gain
    rest = x[max(k, 0):][: len(buf)]
    buf[: len(rest)] += rest * gain


def drum_loop(bpm, bars, hits, pattern):
    """pattern: {voice: [(step, gain), ...]} on a 16th grid."""
    step = 60.0 / bpm / 4.0
    n = int(round(bars * 16 * step * SR))
    buf = np.zeros(n)
    for voice, events in pattern.items():
        for s, g in events:
            place(buf, hits[voice], s * step, g)
    return np.tanh(norm(buf, 1.3)) * 0.97


def note_line(bpm, bars, notes, voice):
    """notes: [(step, length_steps, semitone)]"""
    step = 60.0 / bpm / 4.0
    n = int(round(bars * 16 * step * SR))
    buf = np.zeros(n)
    for s, length, semi in notes:
        place(buf, voice(C2 * 2 ** (semi / 12.0), length * step), s * step)
    return norm(buf)


def build_loops(vcsl_dir, rng):
    hit = lambda stem, s: trim(decode_mono(vcsl_dir / f"{stem}.wav"), s)
    hits = {
        "k": fade(norm(kick(0.45, 300, 50, 0.025, 0.12, click=0.5, drive=2.2, rng=rng)), 0.001, 0.03),
        "k8": fade(norm(kick(0.9, 200, 43.65, 0.02, 0.3, click=0.2, drive=1.6, rng=rng)), 0.001, 0.05),
        "s": hit("Snare2_HitSN_v9_rr1_Mid", 0.5), "c": hit("Clap_rr1", 0.4),
        "h": hit("HiHat_HitC_v4_rr1_Mid", 0.15), "o": hit("HiHat_HitO_rr1_Mid", 0.35),
        "sh": hit("Mid_Shaker_Slap_rr1", 0.2), "cg": hit("Conga_HitN_v3_rr1_Sum", 0.5),
        "tu": hit("Tumba_HitN_v4_rr1_Sum", 0.5), "cl": hit("Claves1_Hit_v3_rr1_Mid", 0.25),
        "cb": hit("Cowbell2_Muted_v3_rr1_Mid", 0.3), "st": hit("Snare2_stick_v1_rr1_Mid", 0.25),
    }
    every = lambda k, g=1.0, off=0, n=32: [(s, g) for s in range(off, n, k)]
    loops = []
    loops.append(("House Drums 124", "Drums", 124, 2, drum_loop(124, 2, hits, {
        "k": every(4), "c": every(8, 0.8, 4), "h": every(2, 0.35), "o": every(4, 0.4, 2)})))
    loops.append(("Trap Drums 140", "Drums", 140, 2, drum_loop(140, 2, hits, {
        "k8": [(0, 1), (6, 0.9), (10, 0.8), (16, 1), (19, 0.8), (26, 0.9)], "c": [(8, 0.9), (24, 0.9)],
        "h": every(2, 0.3) + [(13, 0.25), (15, 0.25), (29, 0.25), (30, 0.3), (31, 0.35)], "o": [(22, 0.3)]})))
    loops.append(("DnB Drums 174", "Drums", 174, 2, drum_loop(174, 2, hits, {
        "k": [(0, 1), (10, 0.9), (16, 1), (22, 0.7), (26, 0.9)], "s": [(4, 1), (12, 1), (20, 1), (28, 1), (15, 0.3), (31, 0.35)],
        "h": every(2, 0.3), "sh": every(4, 0.2, 1)})))
    loops.append(("Half Step 140", "Drums", 140, 2, drum_loop(140, 2, hits, {
        "k": [(0, 1), (14, 0.8), (16, 1), (27, 0.8)], "s": [(8, 1), (24, 1)], "h": every(4, 0.3, 2), "st": [(11, 0.4), (30, 0.4)]})))
    loops.append(("Hand Perc 100", "Perc", 100, 2, drum_loop(100, 2, hits, {
        "cg": [(0, 1), (3, 0.6), (6, 0.8), (10, 0.7), (16, 1), (19, 0.6), (22, 0.8), (27, 0.7)],
        "tu": [(4, 0.9), (12, 0.9), (14, 0.5), (20, 0.9), (28, 0.9), (30, 0.6)], "sh": every(2, 0.3),
        "cl": [(2, 0.5), (8, 0.5), (11, 0.5), (18, 0.5), (24, 0.5), (27, 0.5)], "cb": [(6, 0.35), (22, 0.35)]})))

    def acid(f, dur):
        n = int((dur + 0.02) * SR)
        t = np.arange(n) / SR
        return fade(np.tanh(2.0 * svf_sweep(saw(f, n), 150 + 3000 * np.exp(-t / 0.07), 0.9)) * np.exp(-t / 0.3), 0.002, 0.02)

    def sub808(f, dur):
        t = t_axis(dur * 1.6)
        return fade(np.tanh(1.5 * np.sin(phase_of(f * (1 + 2.0 * np.exp(-t / 0.018)))) * np.exp(-t / (dur * 0.9))), 0.001, 0.04)

    def reese(f, dur):
        n = int(dur * SR)
        t = np.arange(n) / SR
        x = saw(f * 0.993, n) + saw(f * 1.007, n, 1.3)
        return fade(svf_sweep(x, 350 + 500 * np.sin(TAU * 0.7 * t) ** 2, 0.4), 0.004, 0.02)

    loops.append(("Acid Line 130", "Bass", 130, 2, note_line(130, 2, [
        (0, 2, 0), (2, 1, 0), (3, 1, 12), (4, 2, 0), (6, 1, 3), (7, 1, 0), (8, 2, -2), (10, 1, 10), (11, 1, 0), (12, 1, 0),
        (13, 1, 7), (14, 2, 5), (16, 2, 0), (18, 1, 0), (19, 1, 12), (20, 2, 0), (22, 1, 3), (23, 1, 15), (24, 2, -2),
        (26, 1, 0), (27, 1, 10), (28, 1, 7), (29, 1, 5), (30, 2, 3)], acid)))
    loops.append(("808 Line 140", "Bass", 140, 2, note_line(140, 2, [
        (0, 5, 0), (6, 3, 0), (10, 5, 3), (16, 3, 0), (19, 6, -2), (26, 5, -5)], sub808)))
    loops.append(("Reese Line 174", "Bass", 174, 2, note_line(174, 2, [
        (0, 8, 0), (8, 4, 0), (12, 4, 3), (16, 8, -2), (24, 4, -2), (28, 4, 5)], reese)))
    return loops


# ---------------------------------------------------------------- packaging

def finish_pack(num, slug, title, kind, items, licence, source, note):
    manifest = {
        "id": num, "slug": slug, "name": title, "kind": kind, "licence": licence, "licenceUrl": CC0_URL,
        "source": source, "note": note, "items": items,
    }
    (OUT / slug).mkdir(parents=True, exist_ok=True)
    (OUT / slug / "manifest.json").write_text(json.dumps(manifest, separators=(",", ":")) + "\n")
    size = sum(f.stat().st_size for f in (OUT / slug).iterdir())
    print(f"{slug}: {len(items)} items, {size / 1024:.0f} KB")
    return {"id": num, "slug": slug, "name": title, "kind": kind, "count": len(items), "bytes": size,
            "licence": licence, "source": source, "manifest": f"{slug}/manifest.json"}


def sample_pack(num, slug, title, kind, entries, source, note):
    items = []
    for i, e in enumerate(entries, 1):
        name, cat, x, root, loop, tonal = e[:6]
        fname = f"{i:02d}-{name.lower().replace(' ', '-')}.wav"
        n = write_wav(OUT / slug / fname, x, SR)
        item = {"id": num * 1000 + i, "name": name, "category": cat, "file": fname, "root": root,
                "loop": bool(loop), "tonal": bool(tonal), "sampleRate": SR, "length": n}
        if len(e) > 6:
            item["from"] = e[6]
        items.append(item)
    return finish_pack(num, slug, title, kind, items, "CC0-1.0", source, note)


def loop_pack(num, slug, title, loops, note):
    items = []
    for i, (name, cat, bpm, bars, x) in enumerate(loops, 1):
        fname = f"{i:02d}-{name.lower().replace(' ', '-')}.wav"
        n = write_wav(OUT / slug / fname, x, SR)
        items.append({"id": num * 1000 + i, "name": name, "category": cat, "file": fname,
                      "root": 36 if cat == "Bass" else None, "loop": True, "tonal": False,
                      "bpm": bpm, "bars": bars, "sampleRate": SR, "length": n})
    return finish_pack(num, slug, title, "loop", items, "CC0-1.0", "original", note)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--akwf", required=True, type=pathlib.Path)
    ap.add_argument("--vcsl", required=True, type=pathlib.Path, help="directory holding the VCSL wav files used")
    ap.add_argument("--vcsl-index", type=pathlib.Path, help="json mapping file stem to its path in the VCSL repository")
    args = ap.parse_args()
    index = json.loads(args.vcsl_index.read_text()) if args.vcsl_index else {}

    for child in OUT.glob("*/"):
        shutil.rmtree(child)
    rng = np.random.default_rng(20261203)
    original = "Synthesised for this project by scripts/build_packs.py and dedicated to the public domain"
    packs = build_wavetable_packs(args.akwf)
    packs.append(sample_pack(5, "sub-808", "Sub & 808", "sample", synth_sub_pack(rng), "original", original))
    packs.append(sample_pack(6, "bass-hits", "Bass Hits", "sample", synth_hits_pack(rng), "original", original))
    packs.append(sample_pack(7, "noise-texture", "Noise & Texture", "sample", synth_texture_pack(rng), "original", original))
    packs.append(sample_pack(8, "vcsl-percussion", "VCSL Percussion", "sample", build_vcsl(args.vcsl, index), VCSL_URL,
                             "Versilian Community Sample Library by Versilian Studios; mixed to mono, resampled to 32 kHz, trimmed and normalised"))
    packs.append(loop_pack(9, "loops", "Loops", build_loops(args.vcsl, rng),
                           "Sequenced for this project by scripts/build_packs.py; drum hits from VCSL (CC0) and original synthesis"))
    (OUT / "index.json").write_text(json.dumps({"version": 1, "packs": packs}, indent=1) + "\n")
    total = sum(p["bytes"] for p in packs)
    print(f"total {total / 1e6:.2f} MB, {sum(p['count'] for p in packs)} items")


if __name__ == "__main__":
    main()
