//! A single successful generation. Only local samples are cached. The timeline,
//! shared camera solve, motion bindings, backdrop and transitions stay live.
use super::*;
use std::sync::Arc;

#[derive(Default)]
pub struct EditCache {
    beats: BTreeMap<String, Arc<LocalBeat>>,
    assets: BTreeMap<String, Asset>,
    pub reused: Vec<String>,
    pub rebuilt: Vec<String>,
}
struct LocalBeat {
    key: [u8; 32],
    domain: world::Domain,
    frames: Arc<Vec<Frame>>,
    ticks: BTreeMap<String, TickValue>,
    diagnostics: Vec<Diagnostic>,
    after: Previous,
    placement: [u8; 32],
}
fn digest(bytes: serde_json::Result<Vec<u8>>) -> Result<[u8; 32]> {
    Ok(
        *blake3::hash(&bytes.map_err(|e| Diagnostic::error("E_IR", "EditCache", e.to_string()))?)
            .as_bytes(),
    )
}
pub(super) struct Edit<'a> {
    old: &'a mut EditCache,
    next: EditCache,
    global: [u8; 32],
    keys: BTreeMap<String, [u8; 32]>,
}
impl<'a> Edit<'a> {
    pub fn new(
        old: &'a mut EditCache,
        scene: &SemanticScene,
        parameters: &parameters::Tracks,
    ) -> Result<Self> {
        // Changed math, sweeps (including readout width reservations), fonts or theme
        // invalidate the generation. Formula bodies and display names are local inputs.
        let world: Vec<_> = scene
            .world
            .iter()
            .filter(|(k, _)| !k.starts_with("!display:"))
            .collect();
        let global = digest(serde_json::to_vec(&(
            &scene.dsl_version,
            scene.seed,
            &scene.theme,
            scene.aspect,
            world,
            parameters,
        )))?;
        Ok(Self {
            old,
            next: EditCache::default(),
            global,
            keys: BTreeMap::new(),
        })
    }
    pub fn domain(
        &mut self,
        scene: &SemanticScene,
        b: &Beat,
        w: &BeatTime,
        times: &[CueTime],
    ) -> Result<Option<world::Domain>> {
        let items = b.slots.values().flatten();
        let equations: Vec<_> = items
            .clone()
            .filter_map(|id| scene.equations.get_key_value(id))
            .collect();
        let mut refs = serde_json::to_string(&(b, &equations))
            .map_err(|e| Diagnostic::error("E_IR", "EditCache", e.to_string()))?;
        for id in items {
            if let Some(Value::Expression(s) | Value::Symbolic { expression: s, .. }) =
                scene.world.get(id).map(|e| &e.value)
            {
                refs.push(' ');
                refs.push_str(s);
            }
        }
        let symbols: BTreeSet<_> = refs
            .split(|c: char| !c.is_alphanumeric() && c != '_')
            .collect();
        let aliases: Vec<_> = scene
            .world
            .iter()
            .filter(|(k, _)| {
                k.strip_prefix("!display:").is_some_and(|id| {
                    symbols.contains(id)
                        || !matches!(
                            scene.world.get(id).map(|e| &e.value),
                            Some(Value::Readout(_) | Value::Parameter(_))
                        )
                })
            })
            .collect();
        let key = digest(serde_json::to_vec(&(
            self.global,
            b,
            w,
            times,
            equations,
            aliases,
        )))?;
        self.keys.insert(b.id.clone(), key);
        Ok(self
            .old
            .beats
            .get(&b.id)
            .filter(|c| c.key == key)
            .map(|c| c.domain.clone()))
    }
    pub fn samples(
        &mut self,
        builder: &Layout,
        samples: &[f64],
        camera: &[CameraKey],
        assets: &mut Assets,
        previous: &mut Previous,
        diagnostics: &mut Vec<Diagnostic>,
    ) -> Result<Arc<Vec<Frame>>> {
        let id = &builder.beat.id;
        let key = self.keys[id];
        let poses: Vec<_> = samples.iter().map(|&t| camera_at(camera, t)).collect();
        let placement = digest(serde_json::to_vec(&(samples, &poses, &*previous)))?;
        let entry = if let Some(old) = self
            .old
            .beats
            .get(id)
            .filter(|e| e.key == key && e.placement == placement)
        {
            self.next.reused.push(id.clone());
            old.clone()
        } else {
            self.next.rebuilt.push(id.clone());
            let ticks = std::mem::take(&mut assets.tick_bindings);
            let mut local = Vec::new();
            let frames = samples
                .iter()
                .zip(poses)
                .map(|(&t, pose)| builder.frame(t, pose, assets, previous, &mut local))
                .collect::<Result<_>>()?;
            let ticks = std::mem::replace(&mut assets.tick_bindings, ticks);
            Arc::new(LocalBeat {
                key,
                domain: builder.domain.clone(),
                frames: Arc::new(frames),
                ticks,
                diagnostics: local,
                after: previous.clone(),
                placement,
            })
        };
        for (path, value) in &entry.ticks {
            assets
                .tick_bindings
                .entry(path.clone())
                .or_insert_with(|| value.clone());
        }
        *previous = entry.after.clone();
        diagnostics.extend_from_slice(&entry.diagnostics);
        let frames = entry.frames.clone();
        self.next.beats.insert(id.clone(), entry);
        Ok(frames)
    }
    pub fn restore(&self, assets: &mut Assets) {
        if !self.next.reused.is_empty() {
            for (k, a) in &self.old.assets {
                assets.pool.entry(k.clone()).or_insert_with(|| a.clone());
            }
        }
    }
    pub fn commit(mut self, ir: &ResolvedScene) {
        self.next.assets = ir.assets.clone();
        *self.old = self.next;
    }
}
