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

#[derive(Clone, Copy, Debug)]
pub struct Capacity {
    pub requested: usize,
    pub workers: usize,
    pub slots: usize,
    pub max_slots: usize,
}
impl StreamConfig {
    pub fn capacity(&self, frames: usize, w: u32, h: u32) -> Result<Capacity, String> {
        let len = bytes(w, h)?;
        let (workers, slots) = self.limits(frames, len)?;
        let available = (self.budget_bytes - workers * self.scratch_per_worker) / len;
        // Additional buffers are only materialized when completed frames
        // block behind an earlier one. Never displace a worker or exceed RAM.
        let max_slots = (slots + (workers / 4).min(3))
            .min(available)
            .min(CHUNK_SIZE)
            .min(frames);
        Ok(Capacity {
            requested: frames.min(self.max_workers).min(CHUNK_SIZE),
            workers,
            slots,
            max_slots,
        })
    }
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
    fn worker_bytes(len: usize, scratch: usize) -> Result<usize, String> {
        len.checked_add(scratch)
            .ok_or_else(|| "worker allocation overflow".into())
    }
    /// Minimum declared streaming budget, using the exact worker accounting.
    pub fn minimum_mib(w: u32, h: u32, scratch: usize) -> Result<usize, String> {
        Ok(Self::worker_bytes(bytes(w, h)?, scratch)?.div_ceil(1 << 20))
    }
    pub(crate) fn limits(&self, frames: usize, len: usize) -> Result<(usize, usize), String> {
        let unit = Self::worker_bytes(len, self.scratch_per_worker)?;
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
            // One complete buffer can block on the encoder while all workers paint.
            .min(workers + 1);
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
    /// Caller time waiting for frame callbacks, excluding pipe writes.
    pub wait_s: f64,
    /// Opening the chapter and preparing its sample schedule.
    pub load_s: f64,
    pub startup_s: f64,
    pub drain_s: f64,
    pub initial_slots: usize,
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
            "startup_s":self.startup_s,"drain_s":self.drain_s,
            "wait_s":self.wait_s,"load_s":self.load_s,"initial_slots":self.initial_slots,
            "work_s":self.work_s,"write_s":self.write_s,
            "first_write_s":self.first_write_s,"elapsed_s":self.elapsed_s,"export_s":self.export_s
        })
    }
}

/// Optional experiment observer. Times are monotonic, never presentation timestamps.
pub struct FrameTiming {
    pub frame: usize,
    pub started: Instant,
    pub updated: Option<Instant>,
    pub raster: Option<Instant>,
    pub rendered: Instant,
    pub writing: Instant,
    pub written: Instant,
}
thread_local! {
    static UPDATE:std::cell::Cell<Option<Instant>>=const {std::cell::Cell::new(None)};
    static RASTER:std::cell::Cell<Option<Instant>>=const {std::cell::Cell::new(None)};
    static TRACING:std::cell::Cell<bool>=const {std::cell::Cell::new(false)};
}
/// A custom callback may separate model evaluation from drawing.
pub fn mark_updated() {
    if TRACING.get() {
        UPDATE.set(Some(Instant::now()));
    }
}
pub(super) fn mark_raster() {
    if TRACING.get() && RASTER.get().is_none() {
        RASTER.set(Some(Instant::now()));
    }
}
fn buffer(len: usize) -> Result<Vec<u8>, String> {
    let mut b = Vec::new();
    b.try_reserve_exact(len).map_err(|e| e.to_string())?;
    b.resize(len, 0);
    Ok(b)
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
    stream(n, w, h, output, config, draw, None, &mut Vec::new())
}

#[allow(clippy::too_many_arguments)]
pub(super) fn stream(
    n: usize,
    w: u32,
    h: u32,
    output: &mut impl Write,
    config: StreamConfig,
    draw: impl Fn(usize, &mut [u8]) -> Result<(), String> + Sync,
    mut observe: Option<&mut dyn FnMut(FrameTiming) -> Result<(), String>>,
    recycle: &mut Vec<Vec<u8>>,
) -> Result<StreamReport, String> {
    let tracing = observe.is_some();
    let start = Instant::now();
    let len = bytes(w, h)?;
    if n == 0 {
        return Ok(StreamReport::default());
    }
    let Capacity {
        workers,
        slots,
        max_slots,
        ..
    } = config.capacity(n, w, h)?;
    let mut report = StreamReport {
        frames: n,
        workers,
        slots,
        initial_slots: slots,
        rgba_bytes: slots * len,
        budget_bytes: config.budget_bytes,
        scratch_per_worker: config.scratch_per_worker,
        ..StreamReport::default()
    };
    let (tasks, pending) = mpsc::channel::<(usize, Vec<u8>)>();
    let pending = Mutex::new(pending);
    let (ready, completed) = mpsc::channel();
    // Chapters in a movie share a canvas, but not their memory budgets.
    // Trim before spawning any worker. Only the active window owns buffers.
    recycle.retain(|b| b.len() == len);
    recycle.truncate(slots);
    for i in 0..slots {
        let b = match recycle.pop() {
            Some(b) => b,
            None => buffer(len)?,
        };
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
                .spawn_scoped(scope, move || {
                    if tracing {
                        TRACING.set(true);
                    }
                    loop {
                        let item = rx.lock().unwrap().recv();
                        let Ok((i, mut buf)) = item else { break };
                        let begin = Instant::now();
                        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                            f(i, &mut buf)
                        }))
                        .unwrap_or_else(|_| Err("frame worker panicked".into()));
                        let end = Instant::now();
                        let marks = if tracing {
                            (UPDATE.take(), RASTER.take())
                        } else {
                            (None, None)
                        };
                        let stop = r.is_err();
                        if tx.send(r.map(|_| (i, buf, begin, end, marks))).is_err() || stop {
                            break;
                        }
                    }
                })
                .map_err(|e| e.to_string())?;
        }
        drop(sender);
        // Modulus is fixed even as the live window grows, so parked slots
        // always remain addressable. The writer is the sole allocator.
        let mut reorder = vec![None; max_slots];
        let mut next = 0;
        let mut queued = slots;
        let mut parked = 0;
        let mut grow = true;
        while next < n {
            // Drain completed work before expanding. A busy pipe can leave
            // several frames ready, in which case an extra slot would hurt.
            let result = match results.try_recv() {
                Ok(done) => done,
                Err(mpsc::TryRecvError::Disconnected) => return Err("workers disconnected".into()),
                Err(mpsc::TryRecvError::Empty) => {
                    if grow
                        && report.slots < max_slots
                        && queued < n
                        && parked >= 2
                        && queued - next - parked < workers
                    {
                        if let Ok(extra) = buffer(len) {
                            queue.send((queued, extra)).map_err(|_| "queue closed")?;
                            queued += 1;
                            report.slots += 1;
                            report.rgba_bytes += len;
                        } else {
                            grow = false;
                        }
                    }
                    let waiting = Instant::now();
                    let done = results.recv().map_err(|_| "workers disconnected")?;
                    report.wait_s += waiting.elapsed().as_secs_f64();
                    done
                }
            };
            let (i, b, started, rendered, marks) = result?;
            report.work_s += rendered.duration_since(started).as_secs_f64();
            reorder[i % max_slots] = Some((b, started, rendered, marks));
            parked += 1;
            while let Some((b, started, rendered, (updated, raster))) =
                reorder[next % max_slots].take()
            {
                parked -= 1;
                let writing = Instant::now();
                output
                    .write_all(&b)
                    .map_err(|e| format!("encoder input: {e}"))?;
                let written = Instant::now();
                report.write_s += written.duration_since(writing).as_secs_f64();
                if next == 0 {
                    report.first_write_s = written.duration_since(start).as_secs_f64();
                }
                // Hand the slot back before doing any optional trace I/O.
                if queued < n {
                    queue.send((queued, b)).map_err(|_| "queue closed")?;
                    queued += 1;
                } else {
                    recycle.push(b);
                }
                if let Some(f) = &mut observe {
                    f(FrameTiming {
                        frame: next,
                        started,
                        updated,
                        raster,
                        rendered,
                        writing,
                        written,
                    })?;
                }
                next += 1;
            }
        }
        Ok(())
    })?;
    report.elapsed_s = start.elapsed().as_secs_f64();
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ordered_trace_does_not_change_pixels_or_the_budget() {
        let cfg = StreamConfig {
            max_workers: 8,
            budget_bytes: 8 * 16 + 11 * 64,
            scratch_per_worker: 16,
        };
        let plan = cfg.capacity(40, 4, 4).unwrap();
        assert_eq!((plan.workers, plan.slots, plan.max_slots), (8, 9, 11));
        let mut observed = Vec::new();
        let mut pixels = Vec::new();
        let stats = stream(
            40,
            4,
            4,
            &mut pixels,
            cfg,
            |i, b| {
                mark_updated();
                b.fill(i as u8);
                Ok(())
            },
            Some(&mut |event| {
                assert!(event.started <= event.updated.unwrap());
                assert!(
                    event.updated.unwrap() <= event.rendered && event.rendered <= event.writing
                );
                assert!(event.writing <= event.written);
                observed.push(event.frame);
                Ok(())
            }),
            &mut Vec::new(),
        )
        .unwrap();
        assert_eq!(observed, (0..40).collect::<Vec<_>>());
        assert_eq!(pixels, (0..40u8).flat_map(|k| [k; 64]).collect::<Vec<_>>());
        assert!(stats.rgba_bytes + stats.workers * 16 <= cfg.budget_bytes);
    }
    #[test]
    fn adjacent_chapters_reuse_only_slots_that_fit() {
        let mut recycle = Vec::new();
        let mut output = Vec::new();
        for (value, budget, expected) in [(1, 320, 5), (2, 64, 1), (3, 192, 3)] {
            let config = StreamConfig {
                max_workers: 4,
                budget_bytes: budget,
                scratch_per_worker: 0,
            };
            let prior = recycle.iter().map(Vec::<u8>::as_ptr).collect::<Vec<_>>();
            let r = stream(
                8,
                4,
                4,
                &mut output,
                config,
                |_, b| {
                    b.fill(value);
                    Ok(())
                },
                None,
                &mut recycle,
            )
            .unwrap();
            assert_eq!(recycle.len(), expected);
            assert!(r.rgba_bytes <= budget);
            if !prior.is_empty() {
                assert!(recycle.iter().any(|b| prior.contains(&b.as_ptr())));
            }
        }
        assert_eq!(output, (1..=3u8).flat_map(|x| [x; 512]).collect::<Vec<_>>());
    }
    #[test]
    fn initial_window_has_one_spare_frame_and_no_overcommit() {
        let mut c = StreamConfig {
            max_workers: 8,
            budget_bytes: 1024,
            scratch_per_worker: 16,
        };
        assert_eq!(c.limits(128, 64).unwrap(), (8, 9));
        c.budget_bytes = 320;
        assert_eq!(c.limits(128, 64).unwrap(), (4, 4));
        assert_eq!(c.limits(2, 64).unwrap(), (2, 2));
        assert!(c.limits(128, 305).is_err());
    }
}
