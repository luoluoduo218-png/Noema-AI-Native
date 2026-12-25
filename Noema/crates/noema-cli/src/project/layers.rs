//! Reuse built-in checks only with identical math. For custom code, reuse
//! pixels and their sampled draw values only under the full callback identity.
//! Always rerun the current checks and analytic cross-checks.
use super::*;
use revision::hash as seal;
use tiny_skia::Pixmap;
pub(super) fn valid(record: &Json) -> bool {
    seal(&record["result"]).is_ok_and(|h| record["result_hash"] == h)
}
pub(super) fn write(
    from: &Path,
    to: &Path,
    prev: &Project,
    p: &Project,
    j: usize,
    i: usize,
    old: &Json,
) -> Result<()> {
    let (a, b) = (&prev.chapters[j], &p.chapters[i]);
    let custom = a.custom.is_some() && b.custom.is_some();
    if (!custom && (a.component.is_none() || b.component.is_none()))
        || a.dependency_key != b.dependency_key
    {
        return Ok(());
    }
    if !valid(old) || old["key"] != cache_key(prev, j)? {
        return Ok(());
    }
    let r = &old["result"];
    if !r["verification"]["repair"]["section_mesh"].is_null() {
        return Ok(());
    }
    let report = format!("report-{j}.json");
    if old["files"][&report] != digest(&from.join(&report))? {
        return Ok(());
    }
    let math = |c: &Chapter| {
        seal(&(
            &c.component,
            c.seconds,
            &c.checks,
            &c.invariants,
            &c.depends_on,
        ))
    };
    if !custom && math(a)? != math(b)? {
        return Ok(());
    }
    let mut data = json!({"target":cache_key(p,i)?});
    if custom {
        data["sample_values"] = r["sample_values"].clone();
        data["intervals"] = r["intervals"].clone();
    } else {
        data["probes"] = r["verification"]["checks"].clone();
        if a.contrast == b.contrast && r["control"]["caught"] == true {
            data["control"] = r["control"].clone();
        }
    }
    if (&a.title, &a.label, &a.caption) == (&b.title, &b.label, &b.caption) {
        let proof = format!("proof-{j}.png");
        let src = from.join(&proof);
        let hash = digest(&src)?;
        if old["files"][&proof] == hash {
            let out = to.join(format!("tiles-{i}.png"));
            link_or_copy(&src, &out)?;
            data["strip"] = json!({"hash":hash,"main":r["proof_times"],"extra":r["focus_frames"]});
        }
    }
    store(
        to,
        &format!("reuse-{i}.json"),
        &json!({"hash":seal(&data)?,"data":data}),
    )
}
#[derive(Default)]
pub(super) struct Layer {
    pub probes: Option<Vec<Json>>,
    pub control: Option<Json>,
    pub strip: Option<Strip>,
    pub sample_values: BTreeMap<usize, native::Measurements>,
    pub intervals: Vec<[f64; 2]>,
}
pub(super) struct Strip {
    sheet: Pixmap,
    by_frame: BTreeMap<usize, usize>,
}
impl Strip {
    pub fn open(path: &Path, hash: &Json, main: &Json, extra: &Json) -> Option<Self> {
        if !hash.is_string() || !digest(path).is_ok_and(|h| *hash == h) {
            return None;
        }
        let sheet = Pixmap::load_png(path).ok()?;
        let mut by_frame = BTreeMap::new();
        for (frames, start) in [(main, 0), (extra, 3)] {
            for (j, f) in frames.as_array().into_iter().flatten().enumerate() {
                by_frame.insert(f.as_u64()? as usize, j + start);
            }
        }
        Some(Self { sheet, by_frame })
    }
    fn rect(&self, frame: usize) -> Option<tiny_skia::IntRect> {
        let j = *self.by_frame.get(&frame)?;
        tiny_skia::IntRect::from_xywh(
            (j % 3) as i32 * media::W as i32,
            (j / 3) as i32 * media::H as i32,
            media::W,
            media::H,
        )
    }
    pub fn blit(&self, frame: usize, out: &mut Pixmap, rect: [u32; 4]) -> Option<()> {
        let r = self.rect(frame)?;
        noema_render::preview_blit(
            out,
            &self.sheet,
            rect,
            Some([r.x() as u32, r.y() as u32, r.width(), r.height()]),
        )
        .ok()
    }
    pub fn tile(&self, frame: usize) -> Option<Vec<u8>> {
        Some(self.sheet.clone_rect(self.rect(frame)?)?.take())
    }
}
pub(super) fn load(dir: &Path, p: &Project, i: usize) -> Option<Layer> {
    let mut record = read_json(&dir.join(format!("reuse-{i}.json"))).ok()?;
    let data = record.get_mut("data")?.take();
    if data["target"] != cache_key(p, i).ok()? || record["hash"] != seal(&data).ok()? {
        return None;
    }
    let mut layer = Layer::default();
    if let Some(values) = data["probes"].as_array() {
        if values
            .iter()
            .all(|r| r["passed"] == true && r["actual"].is_number())
        {
            layer.probes = Some(values.clone());
            layer.control = data.get("control").cloned();
        }
    }
    let strip = &data["strip"];
    let path = dir.join(format!("tiles-{i}.png"));
    if let Some(strip) = Strip::open(&path, &strip["hash"], &strip["main"], &strip["extra"]) {
        if p.chapters[i].custom.is_some() {
            layer.sample_values =
                serde_json::from_value(data["sample_values"].clone()).unwrap_or_default();
            layer
                .sample_values
                .retain(|k, _| strip.by_frame.contains_key(k));
            layer.intervals = serde_json::from_value(data["intervals"].clone()).unwrap_or_default();
        }
        layer.strip = Some(strip);
    }
    Some(layer)
}
pub(super) fn result_hash(result: &Json) -> Result<String> {
    seal(result)
}
