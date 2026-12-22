//! Browser ABI. Buffers are owned by this instance; JS copies the result before
//! the next call. The browser and CPU backends use the exact same timeline.
use super::*;
use std::cell::RefCell;
#[derive(Default)]
struct Player {
    input: Vec<u8>,
    scene: Option<ResolvedScene>,
    neighbors: [Option<ResolvedScene>; 2],
    frame: Vec<u8>,
    depth: Vec<u8>,
    depth_at: usize,
}
thread_local! {static PLAYER:RefCell<Player>=RefCell::new(Player::default());}
#[no_mangle]
pub extern "C" fn reserve_scene(n: usize) -> *mut u8 {
    PLAYER.with_borrow_mut(|p| {
        p.input.resize(n, 0);
        p.input.as_mut_ptr()
    })
}
#[no_mangle]
pub extern "C" fn load_scene() -> bool {
    PLAYER.with_borrow_mut(|p| {
        p.scene = serde_json::from_slice(&p.input).ok();
        p.scene.is_some()
    })
}
#[no_mangle]
pub extern "C" fn frame_at(t: f64) -> *const u8 {
    PLAYER.with_borrow_mut(|p| {
        let Some(ir) = p.scene.as_ref() else {
            return std::ptr::null();
        };
        p.frame = serde_json::to_vec(&eval(ir, t).draws).unwrap_or_default();
        p.frame.as_ptr()
    })
}
#[no_mangle]
pub extern "C" fn frame_len() -> usize {
    PLAYER.with_borrow(|p| p.frame.len())
}

#[no_mangle]
pub extern "C" fn load_neighbor(slot: usize) -> bool {
    PLAYER.with_borrow_mut(|p| {
        let Some(neighbor) = p.neighbors.get_mut(slot) else {
            return false;
        };
        *neighbor = serde_json::from_slice(&p.input).ok();
        neighbor.is_some()
    })
}
#[no_mangle]
pub extern "C" fn preview_between(t: f64, factor: f64, slot: usize) -> *const u8 {
    PLAYER.with_borrow_mut(|p| {
        let Some(frame) = p.preview(t, factor, slot) else {
            return std::ptr::null();
        };
        p.frame = serde_json::to_vec(&frame.draws).unwrap_or_default();
        p.frame.as_ptr()
    })
}

impl Player {
    fn preview(&self, t: f64, factor: f64, slot: usize) -> Option<FrameScene> {
        let a = self.scene.as_ref()?;
        let b = self.neighbors.get(slot)?.as_ref()?;
        let mut frame = eval(a, t);
        let proposed = eval(
            b,
            if a.duration > 0. {
                t / a.duration * b.duration
            } else {
                0.
            },
        );
        let known: BTreeMap<_, _> = proposed.draws.iter().map(|d| (&d.id, d)).collect();
        for draw in &mut frame.draws {
            if let Some(other) = known.get(&draw.id) {
                if matches!((&draw.shape, &other.shape), (Shape::Polyline { points: a, .. }, Shape::Polyline { points: b, .. }) if a.len() != b.len())
                {
                    continue;
                }
                if let Some(shape) = super::evaluate::interp(&draw.shape, &other.shape, factor) {
                    draw.shape = shape
                }
            }
        }
        Some(frame)
    }
}

/// Returns the JSON for the vector draws. The depth pass is a straight-alpha
/// RGBA bitmap, inserted before vector draw depth_index(). Negative slot means
/// to evaluate the scene normally, without the neighboring parameter preview.
#[no_mangle]
pub extern "C" fn render_at(t: f64, factor: f64, slot: i32, width: u32, height: u32) -> *const u8 {
    PLAYER.with_borrow_mut(|p| {
        let Some(ir) = p.scene.as_ref() else {
            return std::ptr::null();
        };
        let mut frame = if slot < 0 {
            eval(ir, t)
        } else if let Some(preview) = p.preview(t, factor, slot as usize) {
            preview
        } else {
            return std::ptr::null();
        };
        p.depth.clear();
        if let Some(i) = frame.draws.iter().position(|d| d.shape.is_depth_tested()) {
            let Some(n) = raster3d::pixel_bytes(width, height) else {
                return std::ptr::null();
            };
            let Some(transform) = raster3d::viewport_transform(frame.viewport, width, height)
            else {
                return std::ptr::null();
            };
            if p.depth.try_reserve(n).is_err() {
                return std::ptr::null();
            }
            p.depth.resize(n, 0);
            if raster3d::paint(
                &frame.draws[i..],
                &mut p.depth,
                width,
                height,
                transform,
                false,
            )
            .is_err()
            {
                p.depth.clear();
                return std::ptr::null();
            }
            raster3d::unpremultiply(&mut p.depth);
            p.depth_at = i;
            frame.draws.retain(|d| !d.shape.is_depth_tested());
        }
        p.frame = serde_json::to_vec(&frame.draws).unwrap_or_default();
        p.frame.as_ptr()
    })
}

#[no_mangle]
pub extern "C" fn depth_ptr() -> *const u8 {
    PLAYER.with_borrow(|p| {
        if p.depth.is_empty() {
            std::ptr::null()
        } else {
            p.depth.as_ptr()
        }
    })
}

#[no_mangle]
pub extern "C" fn depth_index() -> usize {
    PLAYER.with_borrow(|p| p.depth_at)
}

/// Reuse the encoder's frame boundary policy when presenting or single-stepping.
#[no_mangle]
pub extern "C" fn sampling_count(seconds: f64, fps: u32) -> f64 {
    FrameClock::new(seconds, fps).map_or(0., |c| c.frames as f64)
}

/// After load_scene, write a JSON selection {select:[...],view?,space?} with
/// reserve_scene, then read the UTF-8 response from this pointer and frame_len().
#[no_mangle]
pub extern "C" fn inspect_frame_at(time: f64, fps: u32) -> *const u8 {
    #[derive(Deserialize)]
    struct Request {
        select: Vec<String>,
        view: Option<String>,
        #[serde(default)]
        space: CoordinateSpace,
    }
    PLAYER.with_borrow_mut(|p| {
        let query = || -> std::result::Result<serde_json::Value, String> {
            let ir = p.scene.as_ref().ok_or("load a scene first")?;
            let request: Request = serde_json::from_slice(&p.input).map_err(|e| e.to_string())?;
            let clock = FrameClock::new(ir.duration, fps)?;
            FrameQuery::new(
                ir,
                clock,
                &request.select,
                request.view.as_deref(),
                request.space,
            )
            .at(time)
        };
        let response = query().unwrap_or_else(|message| serde_json::json!({"error":message}));
        p.frame = serde_json::to_vec(&response).unwrap_or_default();
        p.frame.as_ptr()
    })
}
