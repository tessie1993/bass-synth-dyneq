# Content pack licences

Everything under `docs/packs` is in the public domain under CC0 1.0 Universal
(https://creativecommons.org/publicdomain/zero/1.0/). No attribution is required; the sources
are credited here anyway. The packs are produced by `scripts/build_packs.py`. The factory clip
banks listed below as `clips` are excerpts of public-domain and CC0 MIDI files, converted by
`scripts/build_midi_clips.py` into `crates/dsp/src/factory_clips_ext/midi.rs`; the MIDI files themselves are
not part of the repository.

| Pack | Kind | Source | Licence |
| --- | --- | --- | --- |
| `akwf-analog` | wavetables | Adventure Kid Waveforms (AKWF) by Kristoffer Ekstrand, https://github.com/KristofferKarlAxelEkstrand/AKWF-FREE | CC0 1.0 |
| `akwf-digital` | wavetables | AKWF, https://github.com/KristofferKarlAxelEkstrand/AKWF-FREE | CC0 1.0 |
| `akwf-vocal` | wavetables | AKWF, https://github.com/KristofferKarlAxelEkstrand/AKWF-FREE | CC0 1.0 |
| `akwf-fm-harsh` | wavetables | AKWF, https://github.com/KristofferKarlAxelEkstrand/AKWF-FREE | CC0 1.0 |
| `sub-808` | samples | Original, synthesised by `scripts/build_packs.py` | CC0 1.0 |
| `bass-hits` | samples | Original, synthesised by `scripts/build_packs.py` | CC0 1.0 |
| `noise-texture` | samples | Original, synthesised by `scripts/build_packs.py` | CC0 1.0 |
| `vcsl-percussion` | samples | Versilian Community Sample Library (VCSL) by Versilian Studios LLC, https://github.com/sgossner/VCSL | CC0 1.0 |
| `loops` | loops | Original sequences by `scripts/build_packs.py`; drum hits from VCSL (https://github.com/sgossner/VCSL) and original synthesis | CC0 1.0 |
| `clips: Baroque Keys` | MIDI clip bank | Mutopia Project, https://www.mutopiaproject.org (pieces listed below by Mutopia id) | Public Domain |
| `clips: Preludes & Arpeggios` | MIDI clip bank | Mutopia Project, https://www.mutopiaproject.org (pieces listed below by Mutopia id) | Public Domain |
| `clips: Ragtime` | MIDI clip bank | Mutopia Project, https://www.mutopiaproject.org (pieces listed below by Mutopia id) | Public Domain |
| `clips: Baroque Bass Lines` | MIDI clip bank | Mutopia Project, https://www.mutopiaproject.org (pieces listed below by Mutopia id) | Public Domain |
| `clips: Folk Melodies` | MIDI clip bank | Mutopia Project, https://www.mutopiaproject.org (pieces listed below by Mutopia id) | Public Domain |
| `clips: Koto & Shamisen` | MIDI clip bank | Mutopia Project, https://www.mutopiaproject.org (pieces listed below by Mutopia id) | Public Domain |
| `clips: Classical Themes` | MIDI clip bank | Mutopia Project, https://www.mutopiaproject.org (pieces listed below by Mutopia id) | Public Domain |
| `clips: Chorales & Hymns` | MIDI clip bank | Mutopia Project, https://www.mutopiaproject.org (pieces listed below by Mutopia id) | Public Domain |
| `clips: Romantic Keys` | MIDI clip bank | Mutopia Project, https://www.mutopiaproject.org (pieces listed below by Mutopia id) | Public Domain |
| `clips: Game Tunes` | MIDI clip bank | OpenGameArt: "Indiscriminate MIDI Music" by blitzdoughnuts, https://opengameart.org/content/indiscriminate-midi-music, and "Original MIDI Album" by roppychop, https://opengameart.org/content/original-midi-album | CC0 1.0 |

## Where each licence was read

- AKWF: `LICENSE.md` at the root of https://github.com/KristofferKarlAxelEkstrand/AKWF-FREE
  (https://raw.githubusercontent.com/KristofferKarlAxelEkstrand/AKWF-FREE/master/LICENSE.md) is the
  CC0 1.0 Universal text reproduced below. The single-cycle waveforms from the `AKWF/` folder were
  resampled from 600 to 512 samples, phase aligned, and grouped into 16-frame tables. The
  `AKWF_vgame` and `AKWF_vgamebasic` folders are not used.
- VCSL: `LICENSE` at the root of https://github.com/sgossner/VCSL
  (https://raw.githubusercontent.com/sgossner/VCSL/master/LICENSE) is the CC0 1.0 Universal legal
  code, and its `README.md` states: "This collection is under a Creative Commons 0 license.
  Essentially it's Public Domain- you can do whatever you want with these sounds (even make
  commercial software), no royalties, no credit, no special terms." The recordings were mixed to
  mono, resampled to 32 kHz 16-bit, trimmed and normalised. Each manifest item names its original
  file in the `from` field.
- Original content: the 808, sub, bass hit, noise, texture and loop audio is generated from code in
  this repository. To the extent possible under law, the authors of this project waive all
  copyright and related rights to it under CC0 1.0.
- Mutopia Project: every piece used is marked "Public Domain" on its page,
  https://www.mutopiaproject.org/cgibin/piece-info.cgi?id=<id> ("Copyright: Public Domain", "CC: No
  rights reserved"), and in the `mp:licence` field of its RDF file in the same folder as the MIDI file
  under https://www.mutopiaproject.org/ftp/. The licensing page,
  https://www.mutopiaproject.org/legal.html#publicdomain, states: "The contributor of this music has
  dedicated their contribution into the public domain." and "You can do what you like with
  this music - print it out, sell it, change it, distribute it, record it, and perform it, etc." The music itself
  is by composers who died before 1926 or is traditional. Pieces under any other Mutopia licence
  (CC BY, CC BY-SA) were not used. Clip and Mutopia id per bank:
  - Baroque Keys: Invention 5 (55), Invention 8 (61), Invention 13 (59), Invention 14 (72), Sinfonia
    1 (142), Musette (79), Minuet In G (75), Minuet In G Minor (76), Bourree In A Minor (82),
    Polonaise In G Minor (1016), Tambourin (487), Sonata In C (139).
  - Preludes & Arpeggios: Prelude In C (5), Prelude In C Minor (550), Prelude In D (1496), Prelude
    In D Minor (538), Prelude In E Minor (545), Lute Prelude (60), Little Prelude (69), Etude In C
    (914), Arabesque (203), Guitar Etude 7 (300), Guitar Etude 15 (16), Spinning Wheel (503).
  - Ragtime: Maple Leaf Rag (23), The Entertainer (263), Elite Syncopations (1540), Pineapple Rag
    (1899), Something Doing (1541), The Strenuous Life (1542), Wall Street Rag (1543), Peacherine
    Rag (335), Sugar Cane (467), The Easy Winners (352), St Louis Rag (369), Harlem Rag (443).
  - Baroque Bass Lines: Passacaglia Ground (741), Air Walking Bass (461), Pastoral Continuo (1794),
    Pedal Solo (1202), Royal Theme (690), Fugue Subject In D (693), Chorale Walking Bass (379),
    Musette Drone (79), Bourree Walking Bass (82), Invention Bass In A (59), Cold Song Bass (2243),
    Serse Aria Bass (2242).
  - Folk Melodies: Greensleeves (1265), Soldiers Joy (510), Oats And Beans (888), The Water Of Tyne
    (889), The Holly And The Ivy (644), Good King Wenceslas (905), The First Noel (1243), St Columba
    (526), New Britain (1283), La Native (679), Les Graces (680), St Denio (1291).
  - Koto & Shamisen: Banzai Bushi (1759), Noue Bushi (1761), Umewa Saitaka (1762), Saakorasa (1764),
    Soushi Bushi (1768), O Edo Nihonbashi (1963), Riukiu Bushi (1965), Inshu Inaba (1967), Kappore
    (1968), Sakura Miyotote (1971), Oki No Taisen (1981), Echigo Jishi (1985).
  - Classical Themes: Ode To Joy (528), Little Night Music (900), Turkish Rondo (108), Fur Elise
    (931), Mountain King (1888), Minute Waltz (483), Thunder And Lightning (610), Wooden Soldiers
    (1806), Pathetique Adagio (295), Moment Musical (1023), Sonatina In C (232), Fairest Isle (268).
  - Chorales & Hymns: Aus Meines Herzens (378), Ich Dank Dir (379), Passion Chorale (107), Nun Komm
    (982), Old Hundredth (194), Winchester New (197), Easter Hymn (442), Dundee (1236), Es Ist Ein
    Ros (1240), Crusaders Hymn (1234), Lyons (1257), Adeste Fideles (367).
  - Romantic Keys: Prelude Op 28 No 4 (468), Prelude Op 28 No 7 (470), Raindrop Prelude (471),
    Prelude Op 28 No 20 (472), Gymnopedie 1 (37), Gymnopedie 3 (39), Traumerei (504), Ases Death
    (246), Morning Prayer (2032), Old French Song (2080), Waltz In G (2164), Intermezzo In A (535).
- OpenGameArt: https://opengameart.org/content/indiscriminate-midi-music (`midis_2.zip`, "A
  collection of public domain MIDIs I composed") and https://opengameart.org/content/original-midi-album
  (`roppy-music-midi.zip`) both show "License(s): CC0" on the page; the files are the authors' own
  compositions. Game Tunes clips are named after the tracks they come from (file in brackets):
  - Game Tunes: Back To Square One (bunny.mid), Intertechnical (e1m2.mid), To Rue Them All
    (e3m8.mid), Down Above (map0.mid), Fragments Of Anarchy (map1.mid), Trodden Dawn Down
    (e1m2.mid), Bamboo Bandoliers (temple.mid), Broken Arm (Broken_Arm.mid), Casual Afternoon
    (Casual_Afternoon.mid), Icy Garden (Icy_Garden.mid), Standardized Anxiety
    (Standardized_Anxiety.mid), Without Time (Without_Time.mid).
- Excerpting: each clip is at most 64 sixteenths and 60 notes of one file, quantised to a 1/32 grid,
  moved to a reference root, reduced to one line where noted and with velocities scaled to 16 levels.

## CC0 1.0 Universal

```text
CC0 1.0 Universal

Statement of Purpose

The laws of most jurisdictions throughout the world automatically confer
exclusive Copyright and Related Rights (defined below) upon the creator and
subsequent owner(s) (each and all, an "owner") of an original work of
authorship and/or a database (each, a "Work").

Certain owners wish to permanently relinquish those rights to a Work for the
purpose of contributing to a commons of creative, cultural and scientific
works ("Commons") that the public can reliably and without fear of later
claims of infringement build upon, modify, incorporate in other works, reuse
and redistribute as freely as possible in any form whatsoever and for any
purposes, including without limitation commercial purposes. These owners may
contribute to the Commons to promote the ideal of a free culture and the
further production of creative, cultural and scientific works, or to gain
reputation or greater distribution for their Work in part through the use and
efforts of others.

For these and/or other purposes and motivations, and without any expectation
of additional consideration or compensation, the person associating CC0 with a
Work (the "Affirmer"), to the extent that he or she is an owner of Copyright
and Related Rights in the Work, voluntarily elects to apply CC0 to the Work
and publicly distribute the Work under its terms, with knowledge of his or her
Copyright and Related Rights in the Work and the meaning and intended legal
effect of CC0 on those rights.

1. Copyright and Related Rights. A Work made available under CC0 may be
protected by copyright and related or neighboring rights ("Copyright and
Related Rights"). Copyright and Related Rights include, but are not limited
to, the following:

  i. the right to reproduce, adapt, distribute, perform, display, communicate,
  and translate a Work;

  ii. moral rights retained by the original author(s) and/or performer(s);

  iii. publicity and privacy rights pertaining to a person's image or likeness
  depicted in a Work;

  iv. rights protecting against unfair competition in regards to a Work,
  subject to the limitations in paragraph 4(a), below;

  v. rights protecting the extraction, dissemination, use and reuse of data in
  a Work;

  vi. database rights (such as those arising under Directive 96/9/EC of the
  European Parliament and of the Council of 11 March 1996 on the legal
  protection of databases, and under any national implementation thereof,
  including any amended or successor version of such directive); and

  vii. other similar, equivalent or corresponding rights throughout the world
  based on applicable law or treaty, and any national implementations thereof.

2. Waiver. To the greatest extent permitted by, but not in contravention of,
applicable law, Affirmer hereby overtly, fully, permanently, irrevocably and
unconditionally waives, abandons, and surrenders all of Affirmer's Copyright
and Related Rights and associated claims and causes of action, whether now
known or unknown (including existing as well as future claims and causes of
action), in the Work (i) in all territories worldwide, (ii) for the maximum
duration provided by applicable law or treaty (including future time
extensions), (iii) in any current or future medium and for any number of
copies, and (iv) for any purpose whatsoever, including without limitation
commercial, advertising or promotional purposes (the "Waiver"). Affirmer makes
the Waiver for the benefit of each member of the public at large and to the
detriment of Affirmer's heirs and successors, fully intending that such Waiver
shall not be subject to revocation, rescission, cancellation, termination, or
any other legal or equitable action to disrupt the quiet enjoyment of the Work
by the public as contemplated by Affirmer's express Statement of Purpose.

3. Public License Fallback. Should any part of the Waiver for any reason be
judged legally invalid or ineffective under applicable law, then the Waiver
shall be preserved to the maximum extent permitted taking into account
Affirmer's express Statement of Purpose. In addition, to the extent the Waiver
is so judged Affirmer hereby grants to each affected person a royalty-free,
non transferable, non sublicensable, non exclusive, irrevocable and
unconditional license to exercise Affirmer's Copyright and Related Rights in
the Work (i) in all territories worldwide, (ii) for the maximum duration
provided by applicable law or treaty (including future time extensions), (iii)
in any current or future medium and for any number of copies, and (iv) for any
purpose whatsoever, including without limitation commercial, advertising or
promotional purposes (the "License"). The License shall be deemed effective as
of the date CC0 was applied by Affirmer to the Work. Should any part of the
License for any reason be judged legally invalid or ineffective under
applicable law, such partial invalidity or ineffectiveness shall not
invalidate the remainder of the License, and in such case Affirmer hereby
affirms that he or she will not (i) exercise any of his or her remaining
Copyright and Related Rights in the Work or (ii) assert any associated claims
and causes of action with respect to the Work, in either case contrary to
Affirmer's express Statement of Purpose.

4. Limitations and Disclaimers.

  a. No trademark or patent rights held by Affirmer are waived, abandoned,
  surrendered, licensed or otherwise affected by this document.

  b. Affirmer offers the Work as-is and makes no representations or warranties
  of any kind concerning the Work, express, implied, statutory or otherwise,
  including without limitation warranties of title, merchantability, fitness
  for a particular purpose, non infringement, or the absence of latent or
  other defects, accuracy, or the present or absence of errors, whether or not
  discoverable, all to the greatest extent permissible under applicable law.

  c. Affirmer disclaims responsibility for clearing rights of other persons
  that may apply to the Work or any use thereof, including without limitation
  any person's Copyright and Related Rights in the Work. Further, Affirmer
  disclaims responsibility for obtaining any necessary consents, permissions
  or other rights required for any use of the Work.

  d. Affirmer understands and acknowledges that Creative Commons is not a
  party to this document and has no duty or obligation with respect to this
  CC0 or use of the Work.

For more information, please see
<http://creativecommons.org/publicdomain/zero/1.0/>
```
