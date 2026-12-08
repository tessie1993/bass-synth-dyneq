#!/usr/bin/env python3
"""
Builds the clip banks that come from real MIDI files: crates/dsp/src/factory_clips_ext/midi.rs.

  python3 -I scripts/build_midi_clips.py <dir of MIDI files>            write midi.rs
  python3 -I scripts/build_midi_clips.py <dir> --report                 also print the chosen bars
  python3 -I scripts/build_midi_clips.py <dir> --info <file.mid>        tracks, metre and tempo of one file
  python3 -I scripts/build_midi_clips.py --urls                         where each file is downloaded

The MIDI files are never committed. Every file listed in CLIPS is either dedicated to the public
domain by its typesetter (pieces marked "Public Domain", music by composers who died before 1926
or traditional tunes) or released under CC0 by its composer. The licence of each is recorded in
docs/packs/LICENSES.md. Files are found by base name anywhere under
the directory; a leading "1234-" or "ABC_" on a name is ignored and spaces match underscores.

Each clip is a bar-aligned excerpt of at most 64 sixteenths and 60 notes on a 1/32 grid: the
script scores every window of whole bars and keeps the best, unless the entry pins a bar. Notes are
stored relative to the detected key root; velocities are the file's, in sixteen levels, and a file
with one flat velocity (a typeset score) gets a metric accent instead.
Standard library only. The output is deterministic.
"""

import argparse
import pathlib
import re
import struct
import sys
from fractions import Fraction

ROOT = pathlib.Path(__file__).resolve().parent.parent
OUT = ROOT / "crates" / "dsp" / "src" / "factory_clips_ext" / "midi.rs"
SCORES = "https://www.mutopiaproject.org/ftp/"
GAMES = "https://opengameart.org/sites/default/files/"
MAX_NOTES = 60
MAX_TICKS = 128
FIRST_CATEGORY = 49

# Index order of SCALES in factory_clips.rs (the drum kit scale is left out).
SCALES = [
    ("Minor", (0, 2, 3, 5, 7, 8, 10)),
    ("Phrygian", (0, 1, 3, 5, 7, 8, 10)),
    ("Dorian", (0, 2, 3, 5, 7, 9, 10)),
    ("Harmonic Minor", (0, 2, 3, 5, 7, 8, 11)),
    ("Major", (0, 2, 4, 5, 7, 9, 11)),
    ("Mixolydian", (0, 2, 4, 5, 7, 9, 10)),
    ("Minor Pentatonic", (0, 3, 5, 7, 10)),
    ("Major Pentatonic", (0, 2, 4, 7, 9)),
    ("Lydian", (0, 2, 4, 6, 7, 9, 11)),
    ("Blues", (0, 3, 5, 6, 7, 10)),
]
# Tried in this order, so the common seven-note scales win ties.
SCALE_ORDER = [4, 0, 3, 2, 5, 1, 8, 7, 6, 9]

# Bank name, register the excerpt is moved to by octaves (lowest and highest mean pitch; None keeps it).
BANKS = [
    ("Baroque Keys", None),
    ("Preludes & Arpeggios", None),
    ("Ragtime", None),
    ("Baroque Bass Lines", (34, 46)),
    ("Folk Melodies", (62, 74)),
    ("Koto & Shamisen", (62, 74)),
    ("Classical Themes", (62, 74)),
    ("Chorales & Hymns", None),
    ("Romantic Keys", None),
    ("Game Tunes", None),
]


def clip(bank, name, src, tags, voice="all", **kw):
    return dict(bank=bank, name=name, src=src, tags=tags, voice=voice, **kw)


# bank, clip name, source path (under SCORES, or "cc0:<zip>/<file>"), tags, voice, options:
#   voice   "all" keeps every note, "top" the highest line, "bottom" the lowest line, "outer" both lines
#   tracks  parts to read, numbered track * 16 + channel as --info prints them, or "first" / "last"
#           for the upper / lower staff of a keyboard file (default: all)
#   ts      time scale, MIDI quarters to clip quarters: "1/2" stores eighths as sixteenths (default 1,
#           or 1/2 for files faster than 172 quarters a minute)
#   key     (tonic pitch class, scale index); default: detected, leaning on the note the piece ends on
#   home    tonic pitch class of the piece, when it does not end in its opening key
#   bar     first bar of the excerpt (0-based, after the pickup); default: best scoring window
#   bars    number of bars; default: best scoring
#   pickup  length of the opening partial bar in MIDI quarters (default 0)
#   bpm     tempo in clip quarters, for files that only carry the typesetter's default of 60
CLIPS = [
    clip(0, "Invention 5", "BachJS/BWV776/bach-invention-05/bach-invention-05", "bach baroque invention keys"),
    clip(0, "Invention 8", "BachJS/BWV779/bach-invention-08/bach-invention-08", "bach baroque invention keys"),
    clip(0, "Invention 13", "BachJS/BWV784/bach-invention-13/bach-invention-13", "bach baroque invention keys"),
    clip(0, "Invention 14", "BachJS/BWV785/bach-invention-14/bach-invention-14", "bach baroque invention keys"),
    clip(0, "Sinfonia 1", "BachJS/BWV787/bwv787/bwv787", "bach baroque sinfonia keys"),
    clip(0, "Musette", "BachJS/BWVAnh126/anna-magdalena-22/anna-magdalena-22", "bach baroque dance drone keys", "all", key=(2, 4)),
    clip(0, "Minuet In G", "BachJS/BWVAnh114/anna-magdalena-04/anna-magdalena-04", "baroque minuet dance keys", "all", ts='1/2'),
    clip(0, "Minuet In G Minor", "BachJS/BWVAnh115/anna-magdalena-05/anna-magdalena-05", "baroque minuet dance keys", "all", ts='1/2'),
    clip(0, "Bourree In A Minor", "BachJS/BWV807/bach-english-suite-2-bourree-1/bach-english-suite-2-bourree-1", "bach baroque bourree dance keys", "all", pickup=1),
    clip(0, "Polonaise In G Minor", "BachJS/BWVAnh119/BWV-119/BWV-119", "baroque polonaise dance keys", bpm=92),
    clip(0, "Tambourin", "RameauJP/tambourin/tambourin", "rameau baroque dance keys", "all", pickup=2),
    clip(0, "Sonata In C", "ScarlattiD/ds_sonate_c/ds_sonate_c", "scarlatti baroque sonata keys", "all", pickup=1.5),
    clip(3, "Passacaglia Ground", "BachJS/BWV582/bwv582/bwv582", "bach baroque ground bass", "bottom", tracks=[101], pickup=1, ts='1/2', bar=0),
    clip(3, "Air Walking Bass", "BachJS/BWV1068/air-tromb/air-tromb", "bach baroque walking bass", "bottom", tracks=[68]),
    clip(3, "Pastoral Continuo", "BachJS/BWV208/Sheep/Sheep", "bach baroque continuo bass", "bottom", tracks=[67], home=10, bpm=66),
    clip(3, "Pedal Solo", "BachJS/BWV549/BWV549prelude/BWV549prelude", "bach baroque organ pedal bass", "bottom", tracks=[51]),
    clip(3, "Royal Theme", "BachJS/BWV1079/ricercare/ricercare", "bach baroque fugue subject bass", "bottom", tracks=[16], ts='1/2'),
    clip(3, "Fugue Subject In D", "BachJS/BWV1080/contrapunctusI/contrapunctusI", "bach baroque fugue subject bass", "bottom", ts='1/2'),
    clip(3, "Chorale Walking Bass", "BachJS/BWV347/bwv347/bwv347", "bach baroque chorale walking bass", "bottom", tracks=[33]),
    clip(3, "Musette Drone", "BachJS/BWVAnh126/anna-magdalena-22/anna-magdalena-22", "bach baroque drone octave bass", "bottom", tracks=[33], key=(2, 4)),
    clip(3, "Bourree Walking Bass", "BachJS/BWV807/bach-english-suite-2-bourree-1/bach-english-suite-2-bourree-1", "bach baroque bourree walking bass", "bottom", tracks=[34], pickup=1),
    clip(3, "Invention Bass In A", "BachJS/BWV784/bach-invention-13/bach-invention-13", "bach baroque invention bass", "bottom", tracks=[34]),
    clip(1, "Prelude In C", "BachJS/BWV846/wtk1-prelude1/wtk1-prelude1", "bach baroque prelude arpeggio", bpm=68),
    clip(1, "Prelude In C Minor", "BachJS/BWV847/bwv847a/bwv847a", "bach baroque prelude motor"),
    clip(1, "Prelude In D", "BachJS/BWV850/bwv850a/bwv850a", "bach baroque prelude running", bpm=84),
    clip(1, "Prelude In D Minor", "BachJS/BWV851/bwv851a/bwv851a", "bach baroque prelude triplet arpeggio", "all", tracks='first', ts='3/2'),
    clip(1, "Prelude In E Minor", "BachJS/BWV855/bwv855a/bwv855a", "bach baroque prelude arpeggio"),
    clip(1, "Lute Prelude", "BachJS/BWV999/Bach_Prelude_BWV999/Bach_Prelude_BWV999", "bach baroque prelude lute arpeggio"),
    clip(1, "Little Prelude", "BachJS/BWV926/bach-praeludium-02/bach-praeludium-02", "bach baroque prelude arpeggio"),
    clip(1, "Etude In C", "ChopinFF/O10/chp-10-01/chp-10-01", "chopin romantic etude arpeggio"),
    clip(1, "Arabesque", "BurgmullerJFF/O100/25EF-02/25EF-02", "burgmuller romantic etude"),
    clip(1, "Guitar Etude 7", "CarcassiM/O60/carcassi-op60-07/carcassi-op60-07", "carcassi guitar etude tremolo"),
    clip(1, "Guitar Etude 15", "CarcassiM/O60/carcassi-op60-15/carcassi-op60-15", "carcassi guitar etude arpeggio"),
    clip(1, "Spinning Wheel", "SchubertF/D118/gretchen/gretchen", "schubert romantic ostinato", "all", tracks=[33], home=2),
    clip(2, "Maple Leaf Rag", "JoplinS/maple/maple", "ragtime piano syncopated", "outer", pickup=0.5, key=(8, 4)),
    clip(2, "The Entertainer", "JoplinS/entertainer/entertainer", "ragtime piano syncopated", "outer", key=(0, 4)),
    clip(2, "Elite Syncopations", "JoplinS/EliteSyncopations/EliteSyncopations", "ragtime piano syncopated", "outer", key=(10, 4), bpm=96),
    clip(2, "Pineapple Rag", "JoplinS/PineappleRag/PineappleRag", "ragtime piano syncopated", "outer", key=(10, 4)),
    clip(2, "Something Doing", "JoplinS/SomethingDoing/SomethingDoing", "ragtime piano syncopated", "outer", pickup=0.5, key=(10, 4), bpm=100),
    clip(2, "The Strenuous Life", "JoplinS/TheStrenuousLife/TheStrenuousLife", "ragtime piano syncopated", "outer", key=(0, 4), bpm=100),
    clip(2, "Wall Street Rag", "JoplinS/WallStreetRag/WallStreetRag", "ragtime piano syncopated", "outer", key=(0, 4), bpm=92),
    clip(2, "Peacherine Rag", "JoplinS/peacherine/peacherine", "ragtime piano syncopated", "outer", key=(8, 4)),
    clip(2, "Sugar Cane", "JoplinS/sugar-cane/sugar-cane", "ragtime piano syncopated", "outer", pickup=0.5, key=(10, 4)),
    clip(2, "The Easy Winners", "JoplinS/winners/winners", "ragtime piano syncopated", "outer", key=(8, 4), bpm=96),
    clip(2, "St Louis Rag", "TurpinT/turpin/turpin", "ragtime piano syncopated", "outer", key=(0, 4)),
    clip(2, "Harlem Rag", "TurpinT/turpinhar/turpinhar", "ragtime piano syncopated", "outer", key=(0, 4)),
    clip(3, "Cold Song Bass", "PurcellH/Z628/WhatPowerArtThou/WhatPowerArtThou", "purcell baroque pulse bass", "bottom", tracks='last'),
    clip(3, "Serse Aria Bass", "HandelGF/HWV40/SignorSignorLasciateFarAMe/SignorSignorLasciateFarAMe", "handel baroque continuo bass", "bottom", pickup=0.5),
    clip(4, "Greensleeves", "Traditional/GreensleevesAcc/GreensleevesAcc", "england ballad melody", "top", pickup=1, ts='1/2'),
    clip(4, "Soldiers Joy", "Traditional/soldiers-joy/soldiers-joy", "fiddle reel melody", "top", pickup=1),
    clip(4, "Oats And Beans", "Traditional/oatsandbeans/oatsandbeans", "england jig melody", "top", tracks='first'),
    clip(4, "The Water Of Tyne", "Traditional/wateroftyne/wateroftyne", "england ballad melody", "top", tracks='first', pickup=0.5),
    clip(4, "The Holly And The Ivy", "Traditional/thehollyandtheivy/thehollyandtheivy", "england carol melody", "top", pickup=1, ts='1/2'),
    clip(4, "Good King Wenceslas", "Anonymous/GoodKingWenceslas/GoodKingWenceslas", "carol melody", "top", tracks='first', ts='1/2'),
    clip(4, "The First Noel", "Traditional/first_noel/first_noel", "england carol melody", "top", ts='1/2'),
    clip(4, "St Columba", "Traditional/StColumba/StColumba", "ireland hymn melody", "top", pickup=1, key=(2, 4), ts='1/2', bar=0),
    clip(4, "New Britain", "Anonymous/new_britain/new_britain", "america hymn melody", "top", pickup=1, ts='1/2'),
    clip(4, "La Native", "Anonymous/lanative/lanative", "country dance jig", "top", tracks='first', pickup=0.5),
    clip(4, "Les Graces", "Anonymous/lesgraces/lesgraces", "country dance jig", "top", tracks='first', pickup=1.5, home=7),
    clip(4, "St Denio", "Traditional/st_denio/st_denio", "wales hymn melody", "top", pickup=1, ts='1/2'),
    clip(6, "Ode To Joy", "BeethovenLv/ode/ode", "beethoven symphony theme", "top", tracks='first', ts='1/2'),
    clip(6, "Little Night Music", "MozartWA/KV525/eine-kleine-nachtmusik-mvt1/eine-kleine-nachtmusik-mvt1", "mozart serenade theme", "top", tracks='first'),
    clip(6, "Turkish Rondo", "MozartWA/KV331/KV331_3_RondoAllaTurca/KV331_3_RondoAllaTurca", "mozart rondo theme", "top", tracks='first', bpm=120),
    clip(6, "Fur Elise", "BeethovenLv/WoO59/fur_Elise_WoO59/fur_Elise_WoO59", "beethoven bagatelle theme", "top", tracks='first', pickup=0.5),
    clip(6, "Mountain King", "GriegE/O46/Dans_l_antre_du_roi_de_la_montagne/Dans_l_antre_du_roi_de_la_montagne", "grieg theme ostinato", "top", home=11, bar=1),
    clip(6, "Minute Waltz", "ChopinFF/O64/chopin_valse_op64_no1/chopin_valse_op64_no1", "chopin waltz theme", "top", tracks='first', key=(1, 4)),
    clip(6, "Thunder And Lightning", "StraussJJ/O324/blitz/blitz", "strauss polka theme", "top"),
    clip(6, "Wooden Soldiers", "TchaikovskyPI/O39/05MarchOfTheWoodenSoldiers/05MarchOfTheWoodenSoldiers", "tchaikovsky march theme", "top", tracks='first'),
    clip(6, "Pathetique Adagio", "BeethovenLv/O13/pathetique-2/pathetique-2", "beethoven sonata theme", "top", tracks='first'),
    clip(6, "Moment Musical", "SchubertF/D780/MomentsNo3/MomentsNo3", "schubert theme dance", "top", tracks='first', bar=2, bars=4, home=5),
    clip(6, "Sonatina In C", "KuhlauF/O20/sonatine-1-allegro/sonatine-1-allegro", "kuhlau sonatina theme", "top", tracks='first', home=0),
    clip(6, "Fairest Isle", "PurcellH/FairestIsle/FairestIsle", "purcell baroque air", "top", tracks='first'),
    clip(7, "Aus Meines Herzens", "BachJS/BWV269/bwv_269/bwv_269", "bach baroque chorale", "all", pickup=1),
    clip(7, "Ich Dank Dir", "BachJS/BWV347/bwv347/bwv347", "bach baroque chorale", "all", pickup=1),
    clip(7, "Passion Chorale", "BachJS/O_Haupt_voll_Blut/O_Haupt_voll_Blut", "bach baroque chorale", "all", pickup=1, bpm=66),
    clip(7, "Nun Komm", "BachJS/Nun_komm.28/Nun_komm.28", "bach baroque chorale", bpm=66),
    clip(7, "Old Hundredth", "Anonymous/Old100-orig/Old100-orig", "hymn psalm chords", "all", pickup=4),
    clip(7, "Winchester New", "Anonymous/WinchesterNew/WinchesterNew", "hymn chords", "all", pickup=1),
    clip(7, "Easter Hymn", "Anonymous/Easter/Easter", "hymn chords"),
    clip(7, "Dundee", "Anonymous/dundee/dundee", "hymn psalm chords", "all", pickup=1, bpm=84),
    clip(7, "Es Ist Ein Ros", "Anonymous/es_ist_ein_ros/es_ist_ein_ros", "hymn carol chords", bpm=72),
    clip(7, "Crusaders Hymn", "Traditional/crusaders_hymn/crusaders_hymn", "hymn chords", bpm=100),
    clip(7, "Lyons", "HaydnJM/lyons/lyons", "haydn hymn chords", "all", pickup=1, bpm=112),
    clip(7, "Adeste Fideles", "WadeJF/adeste/adeste", "hymn carol chords", "all", pickup=1),
    clip(8, "Prelude Op 28 No 4", "ChopinFF/O28/Chop-28-4/Chop-28-4", "chopin prelude chords", "all", pickup=1),
    clip(8, "Prelude Op 28 No 7", "ChopinFF/O28/Chop-28-7/Chop-28-7", "chopin prelude waltz"),
    clip(8, "Raindrop Prelude", "ChopinFF/O28/Chop-28-15/Chop-28-15", "chopin prelude ostinato"),
    clip(8, "Prelude Op 28 No 20", "ChopinFF/O28/Chop-28-20/Chop-28-20", "chopin prelude chords", "all", key=(0, 0)),
    clip(8, "Gymnopedie 1", "SatieE/gymnopedie_1/gymnopedie_1", "satie slow waltz", bpm=72),
    clip(8, "Gymnopedie 3", "SatieE/gymnopedie_3/gymnopedie_3", "satie slow waltz", bpm=66),
    clip(8, "Traumerei", "SchumannR/O15/SchumannOp15No07/SchumannOp15No07", "schumann romantic slow", "all", pickup=1),
    clip(8, "Ases Death", "GriegE/O46/02-lamortdase/02-lamortdase", "grieg romantic chords"),
    clip(8, "Morning Prayer", "TchaikovskyPI/O39/01MorningPrayer/01MorningPrayer", "tchaikovsky romantic chords"),
    clip(8, "Old French Song", "TchaikovskyPI/O39/16OldFrenchSong/16OldFrenchSong", "tchaikovsky romantic melody", "all", pickup=0.5),
    clip(8, "Waltz In G", "BrahmsJ/O39/waltz-op39-10/waltz-op39-10", "brahms romantic waltz", "all", key=(7, 4)),
    clip(8, "Intermezzo In A", "BrahmsJ/O118/intermezzo/intermezzo", "brahms romantic intermezzo", "all", pickup=1),
    clip(9, "Back To Square One", "cc0:midis_2.zip/bunny.mid", "game bass riff", "bottom", tracks=[16]),
    clip(9, "Intertechnical", "cc0:midis_2.zip/e1m2.mid", "game pizzicato ostinato", "top", tracks=[32]),
    clip(9, "To Rue Them All", "cc0:midis_2.zip/e3m8.mid", "game lead minor", "top", tracks=[16]),
    clip(9, "Down Above", "cc0:midis_2.zip/map0.mid", "game lead guitar", "top", tracks=[16]),
    clip(9, "Fragments Of Anarchy", "cc0:midis_2.zip/map1.mid", "game guitar lead", "top", tracks=[64]),
    clip(9, "Trodden Dawn Down", "cc0:midis_2.zip/e1m2.mid", "game bass riff", "bottom", tracks=[49]),
    clip(9, "Bamboo Bandoliers", "cc0:midis_2.zip/temple.mid", "game bass fingered", "bottom", tracks=[32]),
    clip(9, "Broken Arm", "cc0:roppy-music-midi.zip/Broken_Arm.mid", "game riff", "top", tracks=[1]),
    clip(9, "Casual Afternoon", "cc0:roppy-music-midi.zip/Casual_Afternoon.mid", "game bass", "bottom", tracks=[0]),
    clip(9, "Icy Garden", "cc0:roppy-music-midi.zip/Icy_Garden.mid", "game arpeggio bells", "top", tracks=[1]),
    clip(9, "Standardized Anxiety", "cc0:roppy-music-midi.zip/Standardized_Anxiety.mid", "game ostinato", "top", tracks=[3]),
    clip(9, "Without Time", "cc0:roppy-music-midi.zip/Without_Time.mid", "game riff", "top", tracks=[1]),
    clip(5, "Banzai Bushi", "Traditional/J95000-Banzai-Bushi/J95000-Banzai-Bushi", "japan traditional shamisen", "top", tracks='first'),
    clip(5, "Noue Bushi", "Traditional/J95002-Noue-Bushi/J95002-Noue-Bushi", "japan traditional shamisen", "top", tracks='first'),
    clip(5, "Umewa Saitaka", "Traditional/J95002-UmewaSaitaka/J95002-UmewaSaitaka", "japan traditional shamisen", "top", tracks='first'),
    clip(5, "Saakorasa", "Traditional/J95004-Saakorasa/J95004-Saakorasa", "japan traditional shamisen", "top", tracks='first'),
    clip(5, "Soushi Bushi", "Traditional/J95014-Soushi-Bushi/J95014-Soushi-Bushi", "japan traditional shamisen", "top", tracks='first'),
    clip(5, "O Edo Nihonbashi", "Traditional/JPM007-O-Edo-Nihonbashi/JPM007-O-Edo-Nihonbashi", "japan traditional shamisen", "top", tracks='first', bpm=96),
    clip(5, "Riukiu Bushi", "Traditional/JPM013-Riukiu-Bushi/JPM013-Riukiu-Bushi", "japan traditional shamisen", "top", tracks='first'),
    clip(5, "Inshu Inaba", "Traditional/JPM021-Inshu-Inaba/JPM021-Inshu-Inaba", "japan traditional shamisen", "top", tracks='first'),
    clip(5, "Kappore", "Traditional/JPM024-Kappore/JPM024-Kappore", "japan traditional shakuhachi", "top", tracks='first'),
    clip(5, "Sakura Miyotote", "Traditional/JPM037-Sakura-Miyotote/JPM037-Sakura-Miyotote", "japan traditional koto", "top", tracks='first'),
    clip(5, "Oki No Taisen", "Traditional/JPM077-OkiNoTaisen/JPM077-OkiNoTaisen", "japan traditional koto", "top", tracks='first'),
    clip(5, "Echigo Jishi", "Traditional/JPM096-Echigo-Jishi-hiragana/JPM096-Echigo-Jishi-hiragana", "japan traditional koto", "top", tracks='first'),
]


# ---------------------------------------------------------------- MIDI reading

def varlen(data, i):
    v = 0
    while True:
        b = data[i]
        i += 1
        v = (v << 7) | (b & 0x7F)
        if not b & 0x80:
            return v, i


def read_midi(path):
    data = pathlib.Path(path).read_bytes()
    if data[:4] != b"MThd":
        raise ValueError(f"{path}: not a MIDI file")
    hlen, fmt, ntrk, div = struct.unpack(">IHHH", data[4:14])
    if div & 0x8000:
        raise ValueError(f"{path}: SMPTE time division")
    pos = 8 + hlen
    notes, tempos, sigs, names = [], [], [], {}
    for trk in range(ntrk):
        if data[pos:pos + 4] != b"MTrk":
            break
        (tlen,) = struct.unpack(">I", data[pos + 4:pos + 8])
        i, end = pos + 8, pos + 8 + tlen
        pos = end
        t, status, on = 0, 0, {}
        while i < end:
            dt, i = varlen(data, i)
            t += dt
            b = data[i]
            if b & 0x80:
                status = b
                i += 1
            if status == 0xFF:
                kind = data[i]
                n, i = varlen(data, i + 1)
                body = data[i:i + n]
                i += n
                if kind == 0x51 and n == 3:
                    tempos.append((t, 60_000_000 / int.from_bytes(body, "big")))
                elif kind == 0x58 and n >= 2:
                    sigs.append((t, body[0], 1 << body[1]))
                elif kind == 0x03 and trk not in names:
                    names[trk] = body.decode("latin-1").strip()
            elif status in (0xF0, 0xF7):
                n, i = varlen(data, i)
                i += n
            else:
                hi, ch = status & 0xF0, status & 0x0F
                if hi in (0xC0, 0xD0):
                    i += 1
                    continue
                a, v = data[i], data[i + 1]
                i += 2
                if hi == 0x90 and v > 0:
                    on.setdefault((ch, a), []).append((t, v))
                elif hi == 0x80 or (hi == 0x90 and v == 0):
                    held = on.get((ch, a))
                    if held:
                        t0, v0 = held.pop(0)
                        if t > t0 and ch != 9:
                            notes.append((t0, t - t0, a, v0, trk * 16 + ch))
    notes.sort()
    tempos.sort()
    sigs.sort()
    return dict(div=div, notes=notes, tempos=tempos or [(0, 120.0)], sigs=sigs or [(0, 4, 4)], names=names, ntrk=ntrk)


def info(path):
    m = read_midi(path)
    print(f"{path}: division {m['div']}, {len(m['notes'])} notes")
    print("  metre", [(t / m["div"], f"{n}/{d}") for t, n, d in m["sigs"][:6]])
    print("  tempo", [(t / m["div"], round(b, 1)) for t, b in m["tempos"][:6]])
    for part in sorted({n[4] for n in m["notes"]}):
        ns = [n for n in m["notes"] if n[4] == part]
        if ns:
            grid = min((n[1] for n in ns), default=0) / m["div"]
            print(f"  part {part} {m['names'].get(part // 16, '')!r}: {len(ns)} notes, pitch {min(n[2] for n in ns)}-{max(n[2] for n in ns)}, "
                  f"first at {ns[0][0] / m['div']:.2f}, shortest {grid:.3f}, velocities {sorted({n[3] for n in ns})[:8]}")


# ---------------------------------------------------------------- excerpt building

def reduce_voice(notes, voice):
    """notes: (start, end, pitch, vel) in exact ticks. Returns the kept notes, sorted."""
    best = {}
    for s, e, p, v in notes:
        k = (s, p)
        if k not in best or e > best[k][1]:
            best[k] = (s, e, p, v)
    notes = sorted(best.values())
    if voice == "all":
        out = []
        last = {}
        for s, e, p, v in notes:
            if p in last and out[last[p]][1] > s:
                a = out[last[p]]
                out[last[p]] = (a[0], s, a[2], a[3])
            last[p] = len(out)
            out.append((s, e, p, v))
        return out
    sign = 1 if voice == "top" else -1
    by_start = {}
    for n in notes:
        cur = by_start.get(n[0])
        if cur is None or sign * n[2] > sign * cur[2]:
            by_start[n[0]] = n
    line = []
    for s in sorted(by_start):
        n = by_start[s]
        if line and line[-1][1] > s:
            prev = line[-1]
            if sign * prev[2] > sign * n[2] and prev[1] - s > Fraction(1, 2):
                continue
            line[-1] = (prev[0], s, prev[2], prev[3])
        line.append(n)
    return line


def key_of(notes, home=None):
    """(tonic pitch class, scale index, notes outside the scale). `home` is the pitch class the piece
    ends on in the bass: its major or minor key wins when at most a tenth of the notes fall outside."""
    if not notes:
        return 0, 4, 0
    weight = [0.0] * 12
    for s, l, p, v in notes:
        weight[p % 12] += l
    total = sum(weight) or 1.0
    low_first = min((n for n in notes if n[0] == notes[0][0]), key=lambda n: n[2])[2] % 12
    last = max(notes, key=lambda n: (n[0], -n[2]))[2] % 12
    best = None
    for rank, si in enumerate(SCALE_ORDER):
        steps = SCALES[si][1]
        for root in range(12):
            outside = sum(1 for n in notes if (n[2] - root) % 12 not in steps)
            tonic = (weight[root] + 0.6 * weight[(root + 7) % 12]) / total
            tonic += 0.35 * (low_first == root) + 0.25 * (last == root) + 2.0 * (home == root)
            plain = home == root and si in (4, 0, 3) and outside * 10 <= len(notes)
            cost = (not plain, outside, -round(tonic, 6), rank, root)
            if best is None or cost < best[0]:
                best = (cost, root, si, outside)
    return best[1], best[2], best[3]


def build_window(line, t0, span, bar):
    """Quantised notes (start, len, pitch, vel) of the window, and how far the file was off the grid."""
    out, err, off_grid = [], 0.0, 0
    for s, e, p, v in line:
        if s < t0 or s >= t0 + span:
            continue
        qs = int(round(float(s - t0)))
        d = abs(float(s - t0) - qs)
        err += d
        off_grid += d > 0.2
        if qs >= span:
            continue
        ql = max(1, int(round(float(e - s))))
        ql = min(ql, 64, int(span) - qs)
        out.append((qs, ql, p, v))
    out.sort(key=lambda n: (n[0], n[2]))
    return out, off_grid


def tidy(notes, poly):
    """Removes same-pitch overlaps; a mono line also loses every other overlap."""
    notes = sorted(set(notes), key=lambda n: (n[0], n[2]))
    if not poly:
        longest = {}
        for n in notes:
            if n[0] not in longest or n[1] >= longest[n[0]][1]:
                longest[n[0]] = n
        notes = [longest[k] for k in sorted(longest)]
    seen, res = set(), []
    for n in notes:
        if (n[0], n[2]) not in seen:
            seen.add((n[0], n[2]))
            res.append(list(n))
    for i, a in enumerate(res):
        for b in res[i + 1:]:
            if b[0] >= a[0] + a[1]:
                break
            if b[0] > a[0] and (not poly or b[2] == a[2]):
                a[1] = b[0] - a[0]
    return [tuple(n) for n in res]


def score_window(notes, span, bar, beat, k, first, carried, off_grid, poly, pinned, home):
    n = len(notes)
    if n < max(4, k) or n > MAX_NOTES:
        return None
    if not any(x[0] < min(bar, 32) for x in notes):
        return None
    if not any(x[0] + x[1] > span - 32 for x in notes):
        return None
    if off_grid * 20 > n and "bar" not in pinned:
        return None
    root, si, outside = key_of(notes, home)
    if "key" in pinned:
        root, si = pinned["key"]
        outside = sum(1 for x in notes if (x[2] - root) % 12 not in SCALES[si][1])
    if outside * 6 > n:
        return None
    s = 0.9 * k * float(bar) / 32
    s += 3.0 if first == 0 else 0.0
    s += 1.0 if first % 4 == 0 else 0.0
    s += 0.5 if first % 8 == 0 else 0.0
    s += 2.0 if notes[0][0] == 0 else -1.0
    s -= 1.5 * min(carried, 3)
    s -= 2.0 * off_grid
    s -= 2.0 * outside / n
    pitches = {x[2] for x in notes}
    s += 2.0 * min(len(pitches), 8) / 8
    iois = {b[0] - a[0] for a, b in zip(notes, notes[1:]) if b[0] > a[0]}
    s += min(len(iois), 3) / 3
    beats = int(span / beat)
    hit = {int(x[0] // beat) for x in notes}
    s += 1.5 * len(hit) / max(1, beats)
    per_bar = n / (float(span) / 32)
    lo, hi = (6, 24) if poly else (3, 14)
    if per_bar < lo:
        s -= (lo - per_bar) * 0.5
    if per_bar > hi:
        s -= (per_bar - hi) * 0.15
    if not poly:
        s -= 0.5 * (abs(notes[-1][2] - notes[0][2]) > 12)
    spill = sum(1 for x in notes if x[0] + x[1] == span and x[1] >= 16)
    s -= 0.2 * spill
    return s, root, si


def accent(notes, beat, bar, poly):
    """Files with one flat velocity get a metric accent, and a mono line a lift on its peaks."""
    levels = {v for _, _, _, v in notes}
    if len(levels) >= 2:
        return notes
    base = min(max(next(iter(levels)), 9), 11)
    out = []
    for i, (s, l, p, v) in enumerate(notes):
        if s % bar == 0:
            v = base + 2
        elif s % beat == 0:
            v = base + 1
        elif (s * 2) % beat == 0:
            v = base
        else:
            v = base - 1
        if not poly and 0 < i < len(notes) - 1 and notes[i - 1][2] < p > notes[i + 1][2]:
            v += 1
        out.append((s, l, p, v))
    return out


def make_clip(c, midi):
    div = midi["div"]
    tempo0 = midi["tempos"][0][1]
    ts = Fraction(c["ts"]) if "ts" in c else Fraction(1, 2) if tempo0 > 172 else Fraction(1)
    unit = Fraction(8, div) * ts
    tracks = c.get("tracks")
    if tracks in ("first", "last"):
        parts = sorted({n[4] for n in midi["notes"]})
        tracks = [parts[0] if tracks == "first" else parts[-1]]
    raw = [(n[0] * unit, (n[0] + n[1]) * unit, n[2], n[3]) for n in midi["notes"] if tracks is None or n[4] in tracks]
    if not raw:
        raise ValueError(f"{c['name']}: no notes in {c['src']}")
    _, num, den = midi["sigs"][0]
    bar = Fraction(32 * num, den) * ts
    beat = Fraction(32, den) * ts * (3 if den == 8 and num % 3 == 0 else 1)
    poly = c["voice"] in ("all", "outer")
    if c["voice"] == "outer":
        line = sorted(set(reduce_voice(raw, "top")) | set(reduce_voice(raw, "bottom")))
    else:
        line = reduce_voice(raw, c["voice"])
    pickup = Fraction(c.get("pickup", 0)) * 8 * ts
    final = max(n[1] for n in raw)
    home = c.get("home", min((n for n in raw if n[1] == final), key=lambda n: n[2])[2] % 12)
    end = max(n[1] for n in line)
    nbars = int((end - pickup) / bar) + 1
    ks = [k for k in range(1, 17) if (k * bar) % 32 == 0 and k * bar <= MAX_TICKS]
    if "bars" in c:
        ks = [c["bars"]]
    best = None
    starts = [c["bar"]] if "bar" in c else range(nbars)
    for first in starts:
        t0 = pickup + first * bar
        for k in ks:
            span = k * bar
            if span % 32 or span > MAX_TICKS:
                raise ValueError(f"{c['name']}: {k} bars is not a whole clip length")
            notes, off_grid = build_window(line, t0, span, bar)
            notes = tidy(notes, poly)
            carried = sum(1 for s, e, p, v in line if s < t0 < e and e - t0 >= beat)
            sc = score_window(notes, span, bar, beat, k, first, carried, off_grid, poly, c, home)
            if sc is None:
                continue
            key = (round(sc[0], 6), -first, k)
            if best is None or key > best[0]:
                best = (key, first, k, notes, sc[1], sc[2], t0)
    if best is None:
        raise ValueError(f"{c['name']}: no window of {c['src']} fits the clip limits")
    _, first, k, notes, tonic, si, t0 = best
    span = int(k * bar)
    reg = BANKS[c["bank"]][1]
    mean = sum(n[2] for n in notes) / len(notes)
    shift = 0
    if reg:
        while mean + shift < reg[0]:
            shift += 12
        while mean + shift > reg[1]:
            shift -= 12
    while min(n[2] for n in notes) + shift < 24:
        shift += 12
    while max(n[2] for n in notes) + shift > 96:
        shift -= 12
    notes = [(s, l, p + shift, max(1, min(16, round(v * 16 / 127)))) for s, l, p, v in notes]
    notes = accent(notes, int(beat) or 8, int(bar), poly)
    notes = [(s, l, p, max(1, min(16, v))) for s, l, p, v in notes]
    low = min(n[2] for n in notes)
    root = low - (low - tonic) % 12
    centre = sorted(n[2] for n in notes)[len(notes) // 2]
    while root + 12 <= centre and root + 12 <= low + 7:
        root += 12
    tempo = [b for t, b in midi["tempos"] if t * unit <= t0] or [midi["tempos"][0][1]]
    bpm = c.get("bpm", tempo[-1] * float(ts))
    lo = int(max(60, min(168, round(bpm) - 6)))
    return dict(c=c, notes=[(s, l, p - root, v) for s, l, p, v in notes], root=root, scale=si, len16=span // 2,
                bpm=(lo, lo + 12), poly=poly, first=first, bars=k, pickup=float(pickup / (8 * ts)))


# ---------------------------------------------------------------- output

def find_files(root):
    found = {}
    for p in sorted(pathlib.Path(root).rglob("*.mid")):
        found.setdefault(re.sub(r"^(\d{4}-|[A-Z]+_)", "", p.name).replace(" ", "_"), p)
    return found


def source_url(src):
    if src.startswith("cc0:"):
        return GAMES + src[4:].split("/")[0]
    return SCORES + src + ".mid"


def base_name(src):
    return src.rsplit("/", 1)[1] + ("" if src.startswith("cc0:") else ".mid")


def rust(clips):
    lines = [
        "//! Clip bank tables taken from public-domain and CC0 MIDI files. Generated by",
        "//! `scripts/build_midi_clips.py`; sources and licences are in `docs/packs/LICENSES.md`.",
        "",
        "use super::{x, B::*, X};",
        "",
        "/// Bank and category names, in table order; each holds `PER_BANK` clips.",
        f"pub const BANKS: [&str; {len(BANKS)}] = [{', '.join(chr(34) + b[0] + chr(34) for b in BANKS)}];",
        "pub const PER_BANK: usize = 12;",
        "",
        "pub const T: &[X] = &[",
    ]
    for bi, (bank, _) in enumerate(BANKS):
        lines.append(f"    // {bank}")
        for r in [r for r in clips if r["c"]["bank"] == bi]:
            c = r["c"]
            body = ", ".join(f"({s}, {l}, {o}, {v})" for s, l, o, v in r["notes"])
            lines.append(
                f'    x("{c["name"]}", {FIRST_CATEGORY + bi}, {r["root"]}, {r["scale"]}, {r["bpm"][0]}, {r["bpm"][1]}, '
                f'"{c["tags"]}", N(&[{body}], {r["len16"]}, {"true" if r["poly"] else "false"})),'
            )
    lines.append("];")
    return "\n".join(lines) + "\n"


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("dir", nargs="?")
    ap.add_argument("--report", action="store_true")
    ap.add_argument("--info")
    ap.add_argument("--urls", action="store_true")
    ap.add_argument("--only", help="build only clips whose name contains this text, without writing")
    args = ap.parse_args()
    if args.urls:
        for u in sorted({source_url(c["src"]) for c in CLIPS}):
            print(u)
        return
    if args.info:
        info(args.info)
        return
    if not args.dir:
        ap.error("the directory of MIDI files is required")
    files = find_files(args.dir)
    names = [c["name"] for c in CLIPS]
    if len(set(names)) != len(names):
        raise SystemExit("duplicate clip names")
    cache, clips = {}, []
    for c in CLIPS:
        if args.only and args.only != "*" and args.only not in c["name"]:
            continue
        path = files.get(base_name(c["src"]))
        if path is None:
            raise SystemExit(f"missing {base_name(c['src'])}: download {source_url(c['src'])}")
        if path not in cache:
            cache[path] = read_midi(path)
        try:
            r = make_clip(c, cache[path])
        except ValueError as e:
            if not args.only:
                raise SystemExit(str(e))
            print(e)
            continue
        clips.append(r)
        if args.report or args.only:
            key = "C C# D D# E F F# G G# A A# B".split()[r["root"] % 12] + " " + SCALES[r["scale"]][0]
            print(f"{BANKS[c['bank']][0]:22} {c['name']:26} bars {r['first'] + 1}-{r['first'] + r['bars']} pickup {r['pickup']:g} "
                  f"{len(r['notes'])} notes {r['len16']} steps {key} {r['bpm'][0]} bpm  {base_name(c['src'])}")
        if args.only and args.only != "*":
            roll(r)
    if args.only:
        return
    for bi, (bank, _) in enumerate(BANKS):
        n = sum(1 for r in clips if r["c"]["bank"] == bi)
        if n != 12:
            raise SystemExit(f"{bank}: {n} clips, expected 12")
    OUT.write_text(rust(clips))
    print(f"wrote {OUT.relative_to(ROOT)}: {len(clips)} clips in {len(BANKS)} banks")


def roll(r):
    notes = r["notes"]
    lo, hi = min(n[2] for n in notes), max(n[2] for n in notes)
    for off in range(hi, lo - 1, -1):
        row = ["."] * (r["len16"] * 2)
        for s, l, o, v in notes:
            if o == off:
                row[s] = "0123456789ABCDEFG"[v]
                for k in range(s + 1, s + l):
                    row[k] = "-"
        if any(ch != "." for ch in row):
            print(f"{off:4d} " + "".join(row))


if __name__ == "__main__":
    main()
