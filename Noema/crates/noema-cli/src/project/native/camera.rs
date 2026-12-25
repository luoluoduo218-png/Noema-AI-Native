//! Plan once from a sequence of required world-space boxes. Fixed zoom,
//! look-ahead centering and constant work per sample after the time lookup.
use super::View;
use noema_ir::Point;

struct Key {
    t: f64,
    center: Point,
    low: Point,
    high: Point,
}
pub struct CameraPlan {
    keys: Vec<Key>,
    scale: f64,
}
impl CameraPlan {
    /// Each entry is (local time, [xmin,xmax], [ymin,ymax]).
    pub fn new(boxes: &[(f64, Point, Point)], margin: f64) -> Result<Self, String> {
        if boxes.is_empty()
            || boxes
                .windows(2)
                .any(|p| p[0].0 >= p[1].0 || !(p[1].0 - p[0].0).is_finite())
        {
            return Err("camera needs increasing times".into());
        }
        let mut scale = f64::INFINITY;
        for &(time, x, y) in boxes {
            if !time.is_finite() {
                return Err("invalid camera time".into());
            }
            scale = scale.min(View::fit(x, y, margin)?.scale);
        }
        let half = [(800. - margin) / scale, (450. - margin) / scale];
        let mut keys = Vec::<Key>::with_capacity(boxes.len());
        for &(t, x, y) in boxes {
            let mid = [x[0].midpoint(x[1]), y[0].midpoint(y[1])];
            let low = std::array::from_fn(|k| ([x, y][k][1] - half[k]).min(mid[k]));
            let high = std::array::from_fn(|k| ([x, y][k][0] + half[k]).max(mid[k]));
            if !low.iter().chain(&high).all(|v| v.is_finite()) {
                return Err("invalid camera bounds".into());
            }
            let prev = keys.last().map_or(mid, |p| p.center);
            let center = std::array::from_fn(|k| prev[k].clamp(low[k], high[k]));
            keys.push(Key {
                t,
                center,
                low,
                high,
            });
        }
        // Back-propagate necessary pans to eliminate avoidable movement.
        for i in (0..keys.len() - 1).rev() {
            let next = keys[i + 1].center;
            let key = &mut keys[i];
            key.center = std::array::from_fn(|k| next[k].clamp(key.low[k], key.high[k]));
        }
        Ok(Self { keys, scale })
    }
    /// Assumes linearly interpolated bounds. Clamp ease-in/out to the safe corridor.
    pub fn at(&self, t: f64) -> View {
        let i = self.keys.partition_point(|k| k.t < t);
        let a = &self.keys[i.saturating_sub(1)];
        let b = &self.keys[i.min(self.keys.len() - 1)];
        let view = |k: &Key| View {
            center: k.center,
            scale: self.scale,
        };
        if a.t == b.t {
            return view(a);
        }
        let u = (t - a.t) / (b.t - a.t);
        let mut v = view(a).blend(view(b), u);
        for k in 0..2 {
            let lerp = |x: Point, y: Point| (1. - u) * x[k] + u * y[k];
            v.center[k] = v.center[k].clamp(lerp(a.low, b.low), lerp(a.high, b.high));
        }
        v
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn planning_uses_fixed_zoom_and_keeps_interpolated_bounds_visible() {
        let path = CameraPlan::new(
            &[(0., [-1., 1.], [-1., 1.]), (2., [7., 9.], [-1., 1.])],
            60.,
        )
        .unwrap();
        for t in 0..=16 {
            let q = t as f64 / 16.;
            let view = path.at(q * 2.);
            assert_eq!(view.scale, path.scale);
            for d in [-1., 1.] {
                let [x, y] = view.project([q * 8. + d, d]);
                assert!((59.999..=1540.001).contains(&x));
                assert!((59.999..=840.001).contains(&y));
            }
        }
        assert!(CameraPlan::new(&[], 20.).is_err());
        assert!(CameraPlan::new(&[(1., [0., 1.], [0., 1.]); 2], 20.).is_err());
    }
}
