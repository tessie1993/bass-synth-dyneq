#!/usr/bin/env python3
"""Checks every content-pack manifest entry: file present, decodable, in budget, licensed."""

import json
import pathlib
import struct
import sys
import wave

ROOT = pathlib.Path(__file__).resolve().parent.parent
PACKS = ROOT / "docs" / "packs"
TOTAL_BUDGET = 12 * 1024 * 1024
FILE_BUDGET = 320 * 1024
RUST_MAX_SAMPLES = 262144
ALLOWED_LICENCES = {"CC0-1.0"}


def main():
    errors = []
    err = errors.append
    index = json.loads((PACKS / "index.json").read_text())
    licences = (PACKS / "LICENSES.md").read_text() if (PACKS / "LICENSES.md").is_file() else ""
    if not licences:
        err("docs/packs/LICENSES.md is missing")
    seen_ids = {}
    referenced = {PACKS / "index.json", PACKS / "LICENSES.md"}
    counts = {}
    for entry in index["packs"]:
        slug = entry["slug"]
        mpath = PACKS / entry["manifest"]
        referenced.add(mpath)
        man = json.loads(mpath.read_text())
        if man["licence"] not in ALLOWED_LICENCES:
            err(f"{slug}: licence {man['licence']} is not allowed")
        if not man.get("source") or not man.get("licenceUrl"):
            err(f"{slug}: source or licence url missing")
        if f"`{slug}`" not in licences:
            err(f"{slug}: not listed in LICENSES.md")
        if man["source"].startswith("http") and man["source"] not in licences:
            err(f"{slug}: source url not in LICENSES.md")
        if entry["count"] != len(man["items"]) or entry["kind"] != man["kind"] or entry["id"] != man["id"]:
            err(f"{slug}: index entry does not match the manifest")
        counts[man["kind"]] = counts.get(man["kind"], 0) + len(man["items"])
        for it in man["items"]:
            label = f"{slug}/{it.get('file')}"
            for key in ("id", "name", "category", "file", "root", "loop"):
                if key not in it:
                    err(f"{label}: field {key} missing")
            if it["id"] in seen_ids:
                err(f"{label}: id {it['id']} already used by {seen_ids[it['id']]}")
            seen_ids[it["id"]] = label
            if it["id"] // 1000 != man["id"]:
                err(f"{label}: id {it['id']} is outside the pack's block")
            f = mpath.parent / it["file"]
            referenced.add(f)
            if not f.is_file():
                err(f"{label}: file missing")
                continue
            if f.stat().st_size > FILE_BUDGET:
                err(f"{label}: {f.stat().st_size} bytes is over the per-file budget")
            try:
                with wave.open(str(f), "rb") as w:
                    ch, width, sr, n = w.getnchannels(), w.getsampwidth(), w.getframerate(), w.getnframes()
                    raw = w.readframes(n)
            except (wave.Error, EOFError, struct.error) as e:
                err(f"{label}: not decodable ({e})")
                continue
            if (ch, width) != (1, 2):
                err(f"{label}: expected mono 16-bit, got {ch} ch {width * 8} bit")
                continue
            pcm = struct.unpack(f"<{n}h", raw)
            peak = max(abs(v) for v in pcm) if pcm else 0
            if n == 0 or peak < 3000:
                err(f"{label}: empty or near silent (peak {peak})")
            if man["kind"] == "wavetable":
                if n != it["frames"] * it["frameLength"]:
                    err(f"{label}: {n} samples, expected {it['frames']}x{it['frameLength']}")
            else:
                if n > RUST_MAX_SAMPLES:
                    err(f"{label}: {n} samples exceeds the Rust sample buffer")
                if n != it["length"] or sr != it["sampleRate"]:
                    err(f"{label}: length or sample rate differs from the manifest")
                if it["root"] is not None and not 0 <= it["root"] <= 127:
                    err(f"{label}: bad root {it['root']}")
                if man["kind"] == "loop" and not (it.get("bpm") and it.get("bars")):
                    err(f"{label}: loop without bpm/bars")
                if man["kind"] == "loop":
                    want = it["bars"] * 4 * 60.0 / it["bpm"] * sr
                    if abs(n - want) > 2:
                        err(f"{label}: {n} samples is not {it['bars']} bars at {it['bpm']} bpm")
    on_disk = {p for p in PACKS.rglob("*") if p.is_file()}
    for stray in sorted(on_disk - referenced):
        err(f"unreferenced file {stray.relative_to(PACKS)}")
    total = sum(p.stat().st_size for p in on_disk)
    if total > TOTAL_BUDGET:
        err(f"packs total {total} bytes is over the {TOTAL_BUDGET} budget")
    print(f"{len(index['packs'])} packs, {len(seen_ids)} items {counts}, {total / 1e6:.2f} MB, largest file "
          f"{max(p.stat().st_size for p in on_disk) / 1024:.0f} KB")
    for e in errors:
        print("ERROR", e)
    print("OK" if not errors else f"{len(errors)} problem(s)")
    return 1 if errors else 0


if __name__ == "__main__":
    sys.exit(main())
