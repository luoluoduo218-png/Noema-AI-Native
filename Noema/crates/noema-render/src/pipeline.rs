//! Bounded, frame-granular producer/consumer pipeline. A slot may be rendering,
//! waiting for an earlier frame, or writing. Its allocation never leaves this set.
use crate::{bytes, CHUNK_SIZE};
use std::{
    io::Write,
    sync::{mpsc, Mutex},
    time::Instant,
};

#[derive(Debug, Clone, Copy)]
pub struct StreamConfig {
    pub max_workers: usize,
    /// Pool bytes, including the declared simultaneous scratch requirement.
    /// Does not cover encoder allocations, shared assets or undeclared client data.
    pub budget_bytes: usize,
    pub scratch_per_worker: usize,
}

impl Default for StreamConfig {
    fn default() -> Self {
        Self {
            // Respect an enclosing Rayon pool without starting an additional
            // global pool just to count CPUs in the native exporter.
            max_workers: if rayon::current_thread_index().is_some() {
                rayon::current_num_threads()
            } else {
                std::env::var("RAYON_NUM_THREADS")
                    .ok()
                    .and_then(|v| v.parse().ok())
                    .filter(|&n| n > 0)
                    .unwrap_or_else(|| std::thread::available_parallelism().map_or(1, usize::from))
            }
            .min(CHUNK_SIZE),
            budget_bytes: 256 << 20,
            scratch_per_worker: 0,
        }
    }
}

impl StreamConfig {
    /// Divide CPU and memory between concurrently exporting chapters.
    pub fn shared(self, jobs: usize) -> Self {
        let jobs = jobs.max(1);
        Self {
            max_workers: (self.max_workers / jobs).max(1),
            budget_bytes: self.budget_bytes / jobs,
            ..self
        }
    }
    /// Validate an optional binary-megabyte pool size before starting an encoder.
    pub fn with_budget_mib(mut self, mib: Option<usize>) -> Result<Self, String> {
        if let Some(n) = mib {
            self.budget_bytes = n
                .checked_mul(1 << 20)
                .filter(|&b| b > 0)
                .ok_or("render_budget_mib must be positive and fit in bytes")?;
        }
        Ok(self)
    }
    pub(crate) fn limits(&self, frames: usize, len: usize) -> Result<(usize, usize), String> {
        let unit = len
            .checked_add(self.scratch_per_worker)
            .ok_or("worker allocation overflow")?;
        let workers = frames
            .min(self.max_workers)
            .min(CHUNK_SIZE)
            .min(self.budget_bytes / unit);
        if workers == 0 {
            return Err(format!(
                "need a worker and at least {unit} bytes in stream budget"
            ));
        }
        let slots = ((self.budget_bytes - workers * self.scratch_per_worker) / len)
            .min(frames)
            .min(CHUNK_SIZE)
            .min(workers + workers.div_ceil(2));
        Ok((workers, slots))
    }
}

#[derive(Default, Debug, Clone, Copy)]
pub struct StreamReport {
    pub frames: usize,
    pub workers: usize,
    pub slots: usize,
    pub rgba_bytes: usize,
    pub budget_bytes: usize,
    pub scratch_per_worker: usize,
    /// Overlapping callback durations summed across workers.
    pub work_s: f64,
    pub write_s: f64,
    pub first_write_s: f64,
    /// Includes worker startup and writing, excludes external codec drain.
    pub elapsed_s: f64,
    /// Total encoded export time including FFmpeg startup and drain, when used.
    pub export_s: Option<f64>,
}

impl StreamReport {
    pub fn json(&self) -> serde_json::Value {
        serde_json::json!({
            "renderer":env!("CARGO_PKG_VERSION"),
            "frames":self.frames,"workers":self.workers,"slots":self.slots,
            "rgba_bytes":self.rgba_bytes,"budget_bytes":self.budget_bytes,
            "scratch_per_worker":self.scratch_per_worker,
            "work_s":self.work_s,"write_s":self.write_s,
            "first_write_s":self.first_write_s,"elapsed_s":self.elapsed_s,"export_s":self.export_s
        })
    }
}

/// Render full RGBA frames in parallel and submit in timeline order. The draw
/// callback fills its entire recycled buffer. The writer stays on the caller.
pub fn render_stream(
    n: usize,
    w: u32,
    h: u32,
    output: &mut impl Write,
    config: StreamConfig,
    draw: impl Fn(usize, &mut [u8]) -> Result<(), String> + Sync,
) -> Result<StreamReport, String> {
    let start = Instant::now();
    let len = bytes(w, h)?;
    if n == 0 {
        return Ok(StreamReport::default());
    }
    let (workers, slots) = config.limits(n, len)?;
    let mut report = StreamReport {
        frames: n,
        workers,
        slots,
        rgba_bytes: slots * len,
        budget_bytes: config.budget_bytes,
        scratch_per_worker: config.scratch_per_worker,
        ..StreamReport::default()
    };
    let (tasks, pending) = mpsc::channel::<(usize, Vec<u8>)>();
    let pending = Mutex::new(pending);
    let (ready, completed) = mpsc::channel();
    for i in 0..slots {
        let mut b = Vec::new();
        b.try_reserve_exact(len).map_err(|e| e.to_string())?;
        b.resize(len, 0);
        tasks.send((i, b)).map_err(|_| "queue closed")?;
    }
    std::thread::scope(|scope| -> Result<(), String> {
        // Keep the senders in this scope so every exit (including broken pipe)
        // disconnects idle workers before their implicit join.
        let results = completed;
        let queue = tasks;
        let sender = ready;
        for _ in 0..workers {
            let (tx, rx, f) = (sender.clone(), &pending, &draw);
            std::thread::Builder::new()
                .spawn_scoped(scope, move || loop {
                    let item = rx.lock().unwrap().recv();
                    let Ok((i, mut buf)) = item else { break };
                    let begin = Instant::now();
                    let r =
                        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| f(i, &mut buf)))
                            .unwrap_or_else(|_| Err("frame worker panicked".into()));
                    let stop = r.is_err();
                    if tx
                        .send(r.map(|_| (i, buf, begin.elapsed().as_secs_f64())))
                        .is_err()
                        || stop
                    {
                        break;
                    }
                })
                .map_err(|e| e.to_string())?;
        }
        drop(sender);
        let mut reorder = vec![None; slots];
        let mut next = 0;
        let mut queued = slots;
        while next < n {
            let (i, b, work) = results.recv().map_err(|_| "workers disconnected")??;
            report.work_s += work;
            reorder[i % slots] = Some(b);
            while let Some(b) = reorder[next % slots].take() {
                let now = Instant::now();
                output
                    .write_all(&b)
                    .map_err(|e| format!("encoder input: {e}"))?;
                report.write_s += now.elapsed().as_secs_f64();
                if next == 0 {
                    report.first_write_s = start.elapsed().as_secs_f64()
                }
                next += 1;
                if queued < n {
                    queue.send((queued, b)).map_err(|_| "queue closed")?;
                    queued += 1;
                }
            }
        }
        Ok(())
    })?;
    report.elapsed_s = start.elapsed().as_secs_f64();
    Ok(report)
}
