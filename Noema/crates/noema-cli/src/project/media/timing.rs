//! Trace-only, exact nearest ranks. Stream one chapter at a time in pipe
//! order so no per-frame history is retained across chapter boundaries.
use super::*;

#[derive(Default)]
pub(super) struct Summary {
    index: usize,
    rows: Vec<Json>,
    values: [Vec<u64>; 5],
}
fn ranks(values: &mut [u64]) -> Json {
    if values.is_empty() {
        return Json::Null;
    }
    values.sort_unstable();
    let n = values.len();
    let rank = |p: usize| values[(n * p).div_ceil(100) - 1];
    json!({"n":n,"p50":rank(50),"p95":rank(95),"p99":rank(99),"max":values[n-1]})
}
impl Summary {
    pub fn record(&mut self, i: usize, t: &Json) {
        while self.index < i {
            self.flush();
        }
        for (v, (a, b)) in self.values.iter_mut().zip([
            ("start_us", "rendered_us"),
            ("rendered_us", "write_us"),
            ("write_us", "written_us"),
            ("start_us", "updated_us"),
            ("raster_us", "rendered_us"),
        ]) {
            if let (Some(start), Some(end)) = (t[a].as_u64(), t[b].as_u64()) {
                if let Some(us) = end.checked_sub(start) {
                    v.push(us);
                }
            }
        }
    }
    fn flush(&mut self) {
        let mut row = json!({"rendered":self.values[0].len()});
        for (key, v) in [
            "callback",
            "queue",
            "pipe_write",
            "update",
            "raster_to_return",
        ]
        .iter()
        .zip(&mut self.values)
        {
            if !v.is_empty() {
                row[*key] = ranks(v);
                v.clear();
            }
        }
        self.rows.push(row);
        self.index += 1;
    }
    pub fn finish(mut self, p: &Project, inputs: &[noema_render::ChapterInput]) -> Json {
        while self.index < inputs.len() {
            self.flush();
        }
        for (i, row) in self.rows.iter_mut().enumerate() {
            row["chapter"] = json!(p.chapters[i].id);
            row["frames"] = json!(inputs[i].clock.frames);
            row["skipped_raster_frames"] = json!(inputs[i]
                .clock
                .frames
                .saturating_sub(row["rendered"].as_u64().unwrap() as usize));
        }
        json!({"unit":"us","method":"nearest_rank","chapters":self.rows})
    }
}

#[test]
fn ranks_respect_missing_markers_and_chapter_boundaries() {
    let mut stats = Summary::default();
    for v in (1..=100).rev() {
        stats.record(
            0,
            &json!({"start_us":0,"rendered_us":v,"write_us":101,"written_us":103}),
        );
    }
    stats.record(1, &json!({"start_us":2,"updated_us":3,"rendered_us":10}));
    stats.flush();
    let a = &stats.rows[0];
    assert_eq!(
        a["callback"],
        json!({"n":100,"p50":50,"p95":95,"p99":99,"max":100})
    );
    assert!(a.get("update").is_none());
    assert_eq!(a["pipe_write"]["p99"], 2);
    assert_eq!(stats.rows[1]["update"]["max"], 1);
    assert_eq!(stats.rows[1]["rendered"], 1);
}
