//! Bounded memoization owned by the renderer, shared by frame workers.
//! No ordering assumption: a mismatch always takes the original drawing path.
use super::{layers::PictureKey, skpath, Layer};
use noema_ir::{Draw, FrameScene, Shape};
use std::sync::{
    atomic::{AtomicUsize, Ordering},
    OnceLock,
};

const MAX_PIXELS_BYTES: usize = 12 << 20;
const MAX_OBJECTS: usize = 192;
const MAX_POINTS: usize = 16384;
#[derive(Default)]
pub(super) struct Objects {
    warmup: AtomicUsize,
    sample: OnceLock<Sample>,
    plan: OnceLock<Plan>,
}
struct Sample {
    slots: Vec<Option<Draw>>,
    picture: Option<PictureKey>,
}
struct Prefix {
    count: usize,
    picture: bool,
    size: [u32; 2],
    viewport: [f64; 2],
    background: [u8; 4],
    pixels: OnceLock<Vec<u8>>,
}
struct Plan {
    paths: Vec<Option<tiny_skia::Path>>,
    prefix: Option<Prefix>,
}
#[derive(Default)]
pub(super) struct Reuse<'a> {
    paths: Option<(&'a Sample, &'a Plan)>,
    prefix: Option<&'a Prefix>,
}
impl Sample {
    fn new(scene: &FrameScene, layers: &[Layer<'_>]) -> Self {
        let mut remaining = MAX_POINTS;
        let slots = scene
            .draws
            .iter()
            .take(MAX_OBJECTS)
            .map(|d| {
                if d.shape.is_depth_tested()
                    || d.semantic.len() + d.id.math_id.len() + d.id.instance_path.len() > 1024
                {
                    return None;
                }
                match &d.shape {
                    Shape::Polyline { points, .. } => {
                        remaining = remaining.checked_sub(points.len())?
                    }
                    Shape::Asset { key, .. } if key.len() > 1024 => return None,
                    _ => {}
                }
                Some(d.clone())
            })
            .collect();
        Self {
            slots,
            picture: layers.first().and_then(Layer::backdrop),
        }
    }
    fn plan(&self, scene: &FrameScene, layers: &[Layer<'_>], size: [u32; 2], len: usize) -> Plan {
        let picture = self
            .picture
            .as_ref()
            .is_some_and(|key| layers.first().is_some_and(|l| key.matches(l)));
        // Never cross an intervening layer or the shared depth pass.
        let limit = layers
            .get(usize::from(picture))
            .map_or(usize::MAX, |l| l.before);
        let mut count = 0;
        let mut cost = 0;
        let mut paths = vec![];
        for (i, (slot, d)) in self.slots.iter().zip(&scene.draws).enumerate() {
            let Some(orig) = slot else {
                paths.push(None);
                continue;
            };
            let same = orig.shape == d.shape;
            if count == i
                && i < limit
                && same
                && orig.color == d.color
                && orig.opacity == d.opacity
                && orig.semantic == d.semantic
            {
                count += 1;
                cost += match &d.shape {
                    Shape::Asset { .. } => 16,
                    Shape::Polyline { points, .. } => 1 + points.len() / 8,
                    _ => 1,
                };
            }
            // Paths are independent of paint, opacity, halo and the viewport.
            let path = if same
                && matches!(
                    &d.shape,
                    Shape::Circle { .. } | Shape::Rect { .. } | Shape::Polyline { .. }
                ) {
                super::geometry::outline(&d.shape).and_then(|(p, _)| skpath(&p))
            } else {
                None
            };
            paths.push(path);
        }
        let prefix = (len <= MAX_PIXELS_BYTES && (picture || cost >= 16)).then(|| Prefix {
            count,
            picture,
            size,
            viewport: scene.viewport,
            background: scene.background,
            pixels: OnceLock::new(),
        });
        Plan { paths, prefix }
    }
}
impl Objects {
    pub fn lookup<'a>(
        &'a self,
        scene: &FrameScene,
        layers: &[Layer<'_>],
        size: [u32; 2],
        len: usize,
    ) -> Reuse<'a> {
        // One-off frames and three-tile proofs need no snapshot.
        let Some(sample) = self.sample.get() else {
            if self.warmup.fetch_add(1, Ordering::Relaxed) >= 3 {
                self.sample.get_or_init(|| Sample::new(scene, layers));
            }
            return Reuse::default();
        };
        let plan = self
            .plan
            .get_or_init(|| sample.plan(scene, layers, size, len));
        let prefix = plan.prefix.as_ref().filter(|p| {
            p.size == size
                && p.viewport == scene.viewport
                && p.background == scene.background
                && (!p.picture
                    || layers
                        .first()
                        .is_some_and(|l| sample.picture.as_ref().unwrap().matches(l)))
                && layers
                    .get(usize::from(p.picture))
                    .is_none_or(|l| l.before >= p.count)
                && scene.draws.len() >= p.count
                && sample.slots[..p.count]
                    .iter()
                    .zip(&scene.draws)
                    .all(|(a, b)| a.as_ref() == Some(b))
        });
        Reuse {
            paths: Some((sample, plan)),
            prefix,
        }
    }
}
impl Reuse<'_> {
    pub fn restore(&self, buf: &mut [u8]) -> Option<(usize, usize)> {
        let p = self.prefix?;
        buf.copy_from_slice(p.pixels.get()?);
        Some((p.count, usize::from(p.picture)))
    }
    pub fn capture_after(&self) -> Option<usize> {
        self.prefix
            .filter(|p| p.pixels.get().is_none())
            .map(|p| p.count)
    }
    pub fn capture(&self, buf: &[u8]) {
        if let Some(p) = self.prefix {
            p.pixels.get_or_init(|| buf.to_vec());
        }
    }
    pub fn path(&self, index: usize, d: &Draw) -> Option<&tiny_skia::Path> {
        let (sample, plan) = self.paths?;
        let path = plan.paths.get(index)?.as_ref()?;
        (sample.slots[index].as_ref()?.shape == d.shape).then_some(path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{CpuRenderer, Image, Sampling};
    use noema_ir::VisualInstanceId;

    #[test]
    fn warm_paths_and_pixels_match_cold_after_interleaving_changes() {
        let cpu = CpuRenderer::from_assets(&Default::default());
        let photo = Image::rgba([2, 1], vec![[255, 0, 0, 124], [0, 0, 255, 240]]).unwrap();
        let other = Image::rgba([1, 1], vec![[120, 90, 0, 255]]).unwrap();
        let draw = Draw {
            camera_origin: None,
            screen_offset: [0.; 2],
            id: VisualInstanceId {
                math_id: "a".into(),
                instance_path: "a".into(),
            },
            layer: 0,
            shape: Shape::Circle {
                center: [12., 7.],
                radius: 4.,
            },
            color: [250, 200, 120, 155],
            opacity: 0.65,
            semantic: String::new(),
        };
        let mut frame = FrameScene {
            background: [1, 2, 3, 205],
            viewport: [32., 18.],
            camera: [0.; 3],
            draws: vec![draw.clone(), draw],
        };
        let check = |scene: &FrameScene, image: &Image, before: usize, w: u32| {
            let layers = [Layer::image(
                before,
                [0., 0., 32., 18.],
                image,
                Sampling::Bilinear,
            )];
            let paint = |c: &CpuRenderer| {
                let mut data = vec![55; w as usize * 18 * 4];
                c.render_layers(scene, &layers, w, 18, &mut data).unwrap();
                data
            };
            assert_eq!(
                paint(&cpu),
                paint(&CpuRenderer::from_assets(&Default::default()))
            );
        };
        for _ in 0..7 {
            check(&frame, &photo, 0, 32)
        }
        assert!(cpu
            .objects
            .plan
            .get()
            .unwrap()
            .prefix
            .as_ref()
            .unwrap()
            .pixels
            .get()
            .is_some());
        check(&frame, &other, 0, 32);
        check(&frame, &photo, 1, 32);
        check(&frame, &photo, 0, 48);
        frame.draws[1].opacity = 0.1;
        check(&frame, &photo, 0, 32);
        frame.viewport = [64., 36.];
        frame.draws[0].shape = Shape::Circle {
            center: [25., 8.],
            radius: 3.,
        };
        check(&frame, &photo, 0, 32);
    }

    #[test]
    fn background_only_can_change_without_reusing_stale_pixels() {
        let cpu = CpuRenderer::from_assets(&Default::default());
        let pic = Image::rgba([1, 1], vec![[100, 140, 220, 255]]).unwrap();
        let frame = FrameScene {
            background: [0, 0, 0, 255],
            viewport: [2., 2.],
            camera: [0.; 3],
            draws: vec![],
        };
        let mut data = [0; 16];
        for _ in 0..8 {
            cpu.render_layers(
                &frame,
                &[Layer::image(0, [0., 0., 2., 2.], &pic, Sampling::Bilinear)],
                2,
                2,
                &mut data,
            )
            .unwrap();
            assert_eq!(&data[..4], &[100, 140, 220, 255]);
        }
        cpu.render_layers(&frame, &[], 2, 2, &mut data).unwrap();
        assert_eq!(&data[..4], &[0, 0, 0, 255]);
    }
}
