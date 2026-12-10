//! Device store exports on the page's formats job (`bass_synth_formats::device_store`): table
//! references, content keys, self-contained patch files and the move out of browser storage.
//!
//! Safety: `job` must be a pointer returned by `formats_job_new` and not yet freed.

use crate::formats::FormatsJob;
use bass_synth_formats::device_store::{self as store, Carried, TableRef, TableShape};
use bass_synth_formats::preset::missing;
use bass_synth_formats::preset::push_json_str;
use bass_synth_formats::user_presets;
use core::fmt::Write;
use core::mem::take;

fn input_text(j: &mut FormatsJob) -> String {
    String::from_utf8_lossy(&take(&mut j.input)).into_owned()
}

fn ids_json(ids: impl Iterator<Item = u32>) -> String {
    let list: Vec<String> = ids.map(|id| id.to_string()).collect();
    format!("[{}]", list.join(","))
}

/// `osc=id` lines.
fn refs_of(text: &str) -> Vec<TableRef> {
    text.lines()
        .filter_map(|l| {
            let (o, id) = l.split_once('=')?;
            Some(TableRef {
                osc: o.trim().parse().ok()?,
                id: id.trim().parse().ok()?,
            })
        })
        .collect()
}

/// Content key of the table in buffer 0, `frames` x `cycle` samples (`sized` 0 for the 16 x 1024
/// form): text = the key; returns its length, 0 when no table has that shape.
#[no_mangle]
pub unsafe extern "C" fn formats_table_key(job: *mut FormatsJob, frames: u32, cycle: u32, sized: u32) -> usize {
    let j = &mut *job;
    j.text.clear();
    let shape = TableShape {
        frames: frames as usize,
        cycle: cycle as usize,
        sized: sized != 0,
    };
    if !shape.valid() || j.bufs[0].len() != shape.samples() {
        return 0;
    }
    j.text = store::table_key(&j.bufs[0], shape).into_bytes();
    j.text.len()
}

/// Patch text or a patch file in input -> text = [{"osc","id"}] of the stored tables it plays;
/// returns how many.
#[no_mangle]
pub unsafe extern "C" fn formats_table_refs(job: *mut FormatsJob) -> usize {
    let j = &mut *job;
    let refs = store::table_refs(&input_text(j));
    let mut s = String::from("[");
    for (i, r) in refs.iter().enumerate() {
        let _ = write!(
            s,
            "{}{{\"osc\":{},\"id\":{}}}",
            if i == 0 { "" } else { "," },
            r.osc,
            r.id
        );
    }
    s.push(']');
    j.text = s.into_bytes();
    refs.len()
}

/// Patch text or a patch file in input, path = `osc=id` lines -> out = the text playing those
/// stored tables; returns its length, 0 for other text.
#[no_mangle]
pub unsafe extern "C" fn formats_table_relink(job: *mut FormatsJob) -> usize {
    let j = &mut *job;
    let refs = refs_of(&String::from_utf8_lossy(&take(&mut j.path)));
    let text = input_text(j);
    j.out = store::relink(&text, &refs).unwrap_or_default().into_bytes();
    j.out.len()
}

/// Patch file in input, path = one `osc,frames,cycle,sized,morph,name` line per table in buffers
/// 0.. -> out = the file carrying those tables; returns its length, 0 when the input is not a
/// patch file in the JSON wrapper.
#[no_mangle]
pub unsafe extern "C" fn formats_bundle_write(job: *mut FormatsJob) -> usize {
    let j = &mut *job;
    let meta = String::from_utf8_lossy(&take(&mut j.path)).into_owned();
    let text = input_text(j);
    let flag = |v: &str| v.trim() == "1";
    let mut tables = Vec::new();
    for (i, line) in meta.lines().enumerate().take(j.bufs.len()) {
        let f: Vec<&str> = line.splitn(6, ',').collect();
        let &[osc, frames, cycle, sized, morph, name] = f.as_slice() else {
            continue;
        };
        let (Ok(osc), Ok(frames), Ok(cycle)) = (osc.parse::<usize>(), frames.parse::<usize>(), cycle.parse::<usize>())
        else {
            continue;
        };
        tables.push(Carried {
            osc,
            shape: TableShape {
                frames,
                cycle,
                sized: flag(sized),
            },
            morph: morph.trim().parse().unwrap_or(0),
            name: name.to_string(),
            pcm: take(&mut j.bufs[i]),
        });
    }
    j.out = store::bundle_write(&text, &tables).unwrap_or_default().into_bytes();
    j.out.len()
}

/// Patch file in input -> out = the file without its tables, buffers 0..n = the tables it carries,
/// text = {"tables":[{"osc","frames","cycle","sized","morph","name"}],"skipped":k}; returns n.
#[no_mangle]
pub unsafe extern "C" fn formats_bundle_split(job: *mut FormatsJob) -> usize {
    let j = &mut *job;
    let split = store::bundle_split(&input_text(j));
    let n = split.tables.len().min(j.bufs.len());
    let mut s = String::from("{\"tables\":[");
    for (i, t) in split.tables.into_iter().take(n).enumerate() {
        let _ = write!(
            s,
            "{}{{\"osc\":{},\"frames\":{},\"cycle\":{},\"sized\":{},\"morph\":{},\"name\":",
            if i == 0 { "" } else { "," },
            t.osc,
            t.shape.frames,
            t.shape.cycle,
            t.shape.sized,
            t.morph
        );
        push_json_str(&mut s, &t.name);
        s.push('}');
        j.bufs[i] = t.pcm;
    }
    let _ = write!(s, "],\"skipped\":{}}}", split.skipped);
    j.text = s.into_bytes();
    j.out = split.file.into_bytes();
    n
}

/// Input = the deleted preset's patch, a NUL byte, the patch playing now; out = the open list
/// without the deleted preset -> text = [ids] of the stored tables nothing else plays; returns
/// how many.
#[no_mangle]
pub unsafe extern "C" fn formats_user_presets_orphans(job: *mut FormatsJob) -> usize {
    let j = &mut *job;
    let input = input_text(j);
    let (gone, now) = input.split_once('\0').unwrap_or((input.as_str(), ""));
    let list = user_presets::parse(&String::from_utf8_lossy(&j.out));
    let mut kept: Vec<&str> = list.iter().map(|p| p.patch.as_str()).collect();
    kept.push(now);
    let ids = store::orphans(gone, &kept);
    j.text = ids_json(ids.iter().copied()).into_bytes();
    ids.len()
}

/// Browser-storage list in input, device list in out -> out = the device list with every
/// browser-storage preset put in it; returns the number of presets.
#[no_mangle]
pub unsafe extern "C" fn formats_user_presets_merge(job: *mut FormatsJob) -> usize {
    let j = &mut *job;
    let local = input_text(j);
    let list = store::merge_presets(&String::from_utf8_lossy(&j.out), &local);
    j.out = user_presets::write(&list).into_bytes();
    list.len()
}

/// Text read back from the device in input -> 1 when it holds exactly the list in out.
#[no_mangle]
pub unsafe extern "C" fn formats_user_presets_same(job: *mut FormatsJob) -> u32 {
    let j = &mut *job;
    let back = input_text(j);
    store::same_presets(&String::from_utf8_lossy(&j.out), &back) as u32
}

/// Steps of the move out of browser storage (`device_store::STEP_*` bits) for a store at version
/// `found` holding the browser-storage entries `local` (the same bits).
#[no_mangle]
pub extern "C" fn formats_store_steps(found: u32, local: u32) -> u32 {
    store::migration_steps(found, local)
}

#[no_mangle]
pub extern "C" fn formats_store_version() -> u32 {
    store::STORE_VERSION
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::formats::{
        formats_job_buf_reserve, formats_job_free, formats_job_input, formats_job_new, formats_job_path,
    };

    unsafe fn fill(ptr: *mut u8, s: &str) {
        core::slice::from_raw_parts_mut(ptr, s.len()).copy_from_slice(s.as_bytes());
    }

    unsafe fn put(job: *mut FormatsJob, s: &str) {
        fill(formats_job_input(job, s.len()), s);
    }

    unsafe fn text(job: *const FormatsJob) -> String {
        String::from_utf8((&*job).text.clone()).unwrap()
    }

    unsafe fn out(job: *const FormatsJob) -> String {
        String::from_utf8((&*job).out.clone()).unwrap()
    }

    #[test]
    fn an_exported_file_carries_a_stored_table_and_imports_it_under_a_new_id() {
        unsafe {
            let job = formats_job_new();
            let patch = "BSP8\n0=0.5\n122=10\n2222=900007\n";
            let file = bass_synth_formats::patch_file::write("P", 1, &[], patch);
            put(job, &file);
            assert_eq!(formats_table_refs(job), 1);
            assert_eq!(text(job), r#"[{"osc":1,"id":900007}]"#);

            let pcm: Vec<f32> = (0..2 * 2048).map(|i| (i as f32 * 0.01).sin()).collect();
            core::slice::from_raw_parts_mut(formats_job_buf_reserve(job, 0, pcm.len()), pcm.len())
                .copy_from_slice(&pcm);
            assert!(formats_table_key(job, 2, 2048, 1) > 0);
            assert!(text(job).starts_with("2x2048-"));
            assert_eq!(formats_table_key(job, 3, 2048, 1), 0);

            let meta = "1,2,2048,1,3,Growl, B";
            fill(formats_job_path(job, meta.len()), meta);
            put(job, &file);
            let n = formats_bundle_write(job);
            let bundled = out(job);
            assert_eq!(n, bundled.len());
            assert!(bundled.contains("\"name\":\"Growl, B\""), "{}", &bundled[..400]);

            put(job, &bundled);
            assert_eq!(formats_bundle_split(job), 1);
            assert_eq!(
                text(job),
                r#"{"tables":[{"osc":1,"frames":2,"cycle":2048,"sized":true,"morph":3,"name":"Growl, B"}],"skipped":0}"#
            );
            assert_eq!(out(job), file);
            assert_eq!((&*job).bufs[0].len(), pcm.len());

            let links = "1=900042\n";
            fill(formats_job_path(job, links.len()), links);
            put(job, &file);
            assert!(formats_table_relink(job) > 0);
            put(job, &out(job));
            assert_eq!(formats_table_refs(job), 1);
            assert_eq!(text(job), r#"[{"osc":1,"id":900042}]"#);
            formats_job_free(job);
        }
    }

    #[test]
    fn browser_presets_merge_into_the_device_list_and_the_read_back_is_checked() {
        unsafe {
            let job = formats_job_new();
            put(job, r#"[{"name":"A","patch":"a"}]"#);
            assert_eq!(crate::formats::formats_user_presets_open(job), 1);
            put(job, r#"[{"name":"B","patch":"BSP8\n102=9\n2210=900001\n"}]"#);
            assert_eq!(formats_user_presets_merge(job), 2);
            let merged = out(job);
            put(job, &merged);
            assert_eq!(formats_user_presets_same(job), 1);
            put(job, "");
            assert_eq!(formats_user_presets_same(job), 0);

            put(job, r#"[{"name":"A","patch":"a"}]"#);
            assert_eq!(crate::formats::formats_user_presets_open(job), 1);
            put(job, "BSP8\n102=9\n2210=900001\n\0BSP8\n0=1\n");
            assert_eq!(formats_user_presets_orphans(job), 1);
            assert_eq!(text(job), "[900001]");
            put(job, "BSP8\n102=9\n2210=900001\n\0BSP8\n102=9\n2210=900001\n");
            assert_eq!(formats_user_presets_orphans(job), 0);
            assert_eq!(text(job), "[]");
            formats_job_free(job);
        }
    }

    #[test]
    fn the_move_runs_for_a_store_without_a_version() {
        let v = formats_store_version();
        assert_eq!(formats_store_steps(0, 0), store::STEP_MARK);
        assert_eq!(formats_store_steps(v, 0), 0);
    }

    #[test]
    fn missing_tables_are_planned_remembered_and_searched_through_the_job() {
        unsafe {
            let job = formats_job_new();
            let missing = r#"[{"key":"phreak","name":"Phreak","oscs":[0,1],"label":"A, B use 'Phreak'"}]"#;
            let lib = r#"[{"id":900003,"name":"upload"}]"#;
            put(job, &format!("{missing}\0{lib}\0"));
            formats_missing_plan(job);
            assert!(
                text(job).contains(r#""label":"A, B use 'Phreak'","choose":"Choose file…""#),
                "{}",
                text(job)
            );
            put(job, "");
            fill(formats_job_path(job, 6), "Phreak");
            formats_missing_remember(job, 900003);
            let answers = text(job);
            assert_eq!(answers, "phreak\t900003\n");
            put(job, &format!("{missing}\0{lib}\0{answers}"));
            formats_missing_plan(job);
            assert_eq!(
                text(job),
                r#"{"load":[{"osc":0,"id":900003},{"osc":1,"id":900003}],"prompt":null}"#
            );
            put(job, "a/x.wav\nb/Phreak.wav");
            fill(formats_job_path(job, 8), "Phreak\0b");
            formats_missing_search(job);
            assert!(
                text(job).contains(r#""rows":[{"index":1,"name":"Phreak.wav","folder":"b","match":"same name"}]"#),
                "{}",
                text(job)
            );
            formats_job_free(job);
        }
    }
}

fn split_nul(bytes: &[u8]) -> (String, String) {
    let text = String::from_utf8_lossy(bytes);
    let (a, b) = text.split_once('\0').unwrap_or((&text, ""));
    (a.to_string(), b.to_string())
}

/// Input = a preset's `missing` report member, NUL, the wavetable library JSON, NUL, the remembered
/// answers -> text = `{"load":[{"osc","id"}],"prompt":null|{...}}` (`preset::missing::plan`).
#[no_mangle]
pub unsafe extern "C" fn formats_missing_plan(job: *mut FormatsJob) -> usize {
    let j = &mut *job;
    let input = input_text(j);
    let mut parts = input.splitn(3, '\0');
    let missing = parts.next().unwrap_or("");
    let library = parts.next().unwrap_or("[]");
    let answers = parts.next().unwrap_or("");
    j.text = missing::plan(missing, library, answers).into_bytes();
    j.text.len()
}

/// Input = remembered answers, path = a missing table's key -> text = the answers with that table
/// answered by stored table `id`.
#[no_mangle]
pub unsafe extern "C" fn formats_missing_remember(job: *mut FormatsJob, id: u32) -> usize {
    let j = &mut *job;
    let key = String::from_utf8_lossy(&take(&mut j.path)).into_owned();
    let answers = input_text(j);
    j.text = missing::remember(&answers, &key, id).into_bytes();
    j.text.len()
}

/// Input = relative file paths, one per line, path = table name, NUL, filter text -> text = the
/// search screen with its ranked rows (`preset::missing::search`).
#[no_mangle]
pub unsafe extern "C" fn formats_missing_search(job: *mut FormatsJob) -> usize {
    let j = &mut *job;
    let (name, filter) = split_nul(&take(&mut j.path));
    let paths = input_text(j);
    j.text = missing::search(&name, &paths, &filter).into_bytes();
    j.text.len()
}
