//! Connected runs for one-coordinate expressions. Function values alone do not
//! reveal a pole or a real-domain hole between two finite samples.
use crate::Expr;
use std::collections::BTreeMap;
use std::f64::consts::{FRAC_PI_2, PI, TAU};

#[derive(Clone, Copy)]
struct Interval {
    lo: f64,
    hi: f64,
}

impl Interval {
    fn bounds(values: &[f64]) -> Option<Self> {
        if values.iter().any(|v| !v.is_finite()) {
            return None;
        }
        Some(Self {
            lo: values.iter().copied().fold(f64::INFINITY, f64::min),
            hi: values.iter().copied().fold(f64::NEG_INFINITY, f64::max),
        })
    }

    fn contains_zero(self) -> bool {
        self.lo <= 0. && self.hi >= 0.
    }

    fn power(self, exponent: Self) -> Option<Self> {
        let integer = exponent.lo == exponent.hi && exponent.lo.fract() == 0.;
        if self.lo < 0. && !integer
            || self.contains_zero() && exponent.lo <= 0. && !(integer && exponent.lo == 0.)
        {
            return None;
        }
        let mut result = Self::bounds(&[
            libm::pow(self.lo, exponent.lo),
            libm::pow(self.hi, exponent.lo),
            libm::pow(self.lo, exponent.hi),
            libm::pow(self.hi, exponent.hi),
        ])?;
        if self.contains_zero() && exponent.lo > 0. {
            result.lo = result.lo.min(0.);
            result.hi = result.hi.max(0.);
        }
        Some(result)
    }

    fn contains_phase(self, phase: f64, period: f64) -> bool {
        // Widen the phase calculation for reduction error, including when
        // a pole is the endpoint. Unresolvable large arguments stay ambiguous.
        let margin = 8. * f64::EPSILON * self.lo.abs().max(self.hi.abs()).max(1.);
        ((self.lo - margin - phase) / period).ceil()
            <= ((self.hi + margin - phase) / period).floor()
    }

    fn call(self, name: &str) -> Option<Self> {
        let (lo, hi) = (self.lo, self.hi);
        match name {
            "sqrt" if lo >= 0. => Self::bounds(&[libm::sqrt(lo), libm::sqrt(hi)]),
            "ln" | "log" if lo > 0. => Self::bounds(&[libm::log(lo), libm::log(hi)]),
            "exp" => Self::bounds(&[libm::exp(lo), libm::exp(hi)]),
            "tan" if !self.contains_phase(FRAC_PI_2, PI) => {
                Self::bounds(&[libm::tan(lo), libm::tan(hi)])
            }
            "sin" | "cos" => {
                let (f, peak): (fn(f64) -> f64, f64) = if name == "sin" {
                    (libm::sin, FRAC_PI_2)
                } else {
                    (libm::cos, 0.)
                };
                let mut value = Self::bounds(&[f(lo), f(hi)])?;
                if self.contains_phase(peak, TAU) {
                    value.hi = 1.;
                }
                if self.contains_phase(peak + PI, TAU) {
                    value.lo = -1.;
                }
                Some(value)
            }
            _ => None,
        }
    }
}

/// Returns an enclosure only if every operation stays inside its finite real
/// domain over the interval. Repeated coordinates can widen the enclosure.
fn enclosure(expr: &Expr, symbol: &impl Fn(&str) -> Option<Interval>) -> Option<Interval> {
    use Expr::*;
    match expr {
        Number(v) => Interval::bounds(&[*v]),
        Symbol(name) => symbol(name),
        Call(f, x) => enclosure(x, symbol)?.call(f),
        Binary(op, left, right) => {
            let a = enclosure(left, symbol)?;
            if left == right {
                match op {
                    '*' => return a.power(Interval { lo: 2., hi: 2. }),
                    '-' => return Interval::bounds(&[0.]),
                    _ => {}
                }
            }
            let b = enclosure(right, symbol)?;
            match op {
                '+' => Interval::bounds(&[a.lo + b.lo, a.hi + b.hi]),
                '-' => Interval::bounds(&[a.lo - b.hi, a.hi - b.lo]),
                '*' => Interval::bounds(&[a.lo * b.lo, a.lo * b.hi, a.hi * b.lo, a.hi * b.hi]),
                '/' if !b.contains_zero() => {
                    Interval::bounds(&[a.lo / b.lo, a.lo / b.hi, a.hi / b.lo, a.hi / b.hi])
                }
                '^' => a.power(b),
                _ => None,
            }
        }
    }
}

pub struct CurveComponent<'a> {
    expression: &'a Expr,
    coordinate: &'a str,
    bindings: BTreeMap<String, f64>,
}

impl<'a> CurveComponent<'a> {
    pub fn new(expression: &'a Expr, coordinate: &'a str, bindings: BTreeMap<String, f64>) -> Self {
        Self {
            expression,
            coordinate,
            bindings,
        }
    }

    fn value(&mut self, t: f64) -> Option<f64> {
        *self.bindings.get_mut(self.coordinate)? = t;
        self.expression.eval(&self.bindings).ok()
    }

    /// Can the entire chart range stay connected throughout these parameter
    /// ranges? A negative answer selects per-frame sampling during motion.
    pub fn continuous_over(
        &self,
        range: [f64; 2],
        parameters: &BTreeMap<String, [f64; 2]>,
    ) -> bool {
        enclosure(self.expression, &|name| {
            if name == self.coordinate {
                Interval::bounds(&range)
            } else if let Some(bounds) = parameters.get(name) {
                Interval::bounds(bounds)
            } else {
                Interval::bounds(&[*self.bindings.get(name)?])
            }
        })
        .is_some()
    }

    fn continuous(&self, a: f64, b: f64, remaining: usize) -> bool {
        let valid = enclosure(self.expression, &|name| {
            if name == self.coordinate {
                Interval::bounds(&[a, b])
            } else {
                Interval::bounds(&[*self.bindings.get(name)?])
            }
        })
        .is_some();
        if valid || remaining == 0 {
            return valid;
        }
        // Subdivision helps correlated subexpressions. Failure at the fixed
        // budget leaves a gap, irrespective of apparent slope or jump size.
        let mid = a.midpoint(b);
        mid != a
            && mid != b
            && self.continuous(a, mid, remaining - 1)
            && self.continuous(mid, b, remaining - 1)
    }
}

#[derive(Default)]
pub struct SampledCurve {
    pub paths: Vec<Vec<[f64; 2]>>,
    pub omitted_intervals: usize,
}

// Adaptive subdivision only runs inside a connected interval certified below.
// Use an off-centre probe as well as the midpoint: a whole number of revolutions
// between seed nodes can put every midpoint on the same chord.
struct Refinement<'a, 'x, 'y> {
    x: &'a mut CurveComponent<'x>,
    y: &'a mut CurveComponent<'y>,
    remaining: &'a mut usize,
}
impl Refinement<'_, '_, '_> {
    fn point(&mut self, t: f64) -> Option<[f64; 2]> {
        Some([self.x.value(t)?, self.y.value(t)?])
    }
    fn insert(
        &mut self,
        out: &mut Vec<[f64; 2]>,
        a: f64,
        b: f64,
        end: [f64; 2],
        depth: u8,
    ) -> Option<()> {
        let mid = a.midpoint(b);
        if depth == 0 || *self.remaining == 0 || mid == a || mid == b {
            return Some(());
        }
        let start = *out.last()?;
        // At the standard camera cap (1000 vu/unit), aim for 0.35 vu.
        let deviates = |p: [f64; 2]| {
            let dx = end[0] - start[0];
            let dy = end[1] - start[1];
            let len2 = dx * dx + dy * dy;
            let u = if len2 > 0. {
                (((p[0] - start[0]) * dx + (p[1] - start[1]) * dy) / len2).clamp(0., 1.)
            } else {
                0.
            };
            (p[0] - start[0] - u * dx).powi(2) + (p[1] - start[1] - u * dy).powi(2)
                > 0.00035_f64.powi(2)
        };
        let center = self.point(mid)?;
        if deviates(center) || deviates(self.point(a * 0.723606797749979 + b * 0.276393202250021)?)
        {
            *self.remaining -= 1;
            self.insert(out, a, mid, center, depth - 1)?;
            out.push(center);
            self.insert(out, mid, b, end, depth - 1)?;
        }
        Some(())
    }
}

/// The horizontal coordinate defaults to the sampling variable. Breaks are
/// open boundaries. Each branch receives samples in proportion to its length.
pub fn sample_curve(
    mut horizontal: Option<CurveComponent<'_>>,
    mut vertical: CurveComponent<'_>,
    range: [f64; 2],
    count: usize,
    breaks: &[f64],
) -> SampledCurve {
    let mut result = SampledCurve::default();
    if !(2..=65_536).contains(&count) || range.iter().any(|x| !x.is_finite()) {
        return result;
    }
    if !breaks.is_empty() {
        let mut previous = range[0];
        for &cut in breaks {
            if !(previous < cut && cut < range[1] || previous > cut && cut > range[1]) {
                return result;
            }
            previous = cut;
        }
    }
    vertical.bindings.insert(vertical.coordinate.into(), 0.);
    if let Some(x) = &mut horizontal {
        x.bindings.insert(x.coordinate.into(), 0.);
    }
    let finish = |run: &mut Vec<[f64; 2]>, paths: &mut Vec<Vec<[f64; 2]>>| {
        if run.len() > 1 {
            paths.push(std::mem::take(run));
        } else {
            run.clear();
        }
    };
    // Divide the refinement budget across seed intervals. A high frequency
    // near the start must not consume all samples for the rest of the curve.
    let mut extra = 4096_usize;
    let per_interval = extra.div_ceil(count - 1);
    let connected = horizontal.is_some()
        && vertical.continuous(range[0], range[1], 0)
        && horizontal
            .as_ref()
            .is_some_and(|x| x.continuous(range[0], range[1], 0));
    let mut left = range[0];
    for (index, right) in breaks.iter().copied().chain([range[1]]).enumerate() {
        let steps = if breaks.is_empty() {
            count - 1
        } else {
            (((right - left) / (range[1] - range[0]) * (count - 1) as f64).ceil() as usize).max(2)
        };
        let start_pad = if index > 0 { 0.5 } else { 0. };
        let end_pad = if index < breaks.len() { 0.5 } else { 0. };
        let mut run = Vec::new();
        let mut previous = None;
        for k in 0..=steps {
            let u = (k as f64 + start_pad) / (steps as f64 + start_pad + end_pad);
            let t = if u == 0. {
                left
            } else if u == 1. {
                right
            } else {
                left * (1. - u) + right * u
            };
            let at_break = index > 0 && t == left || index < breaks.len() && t == right;
            let point = if at_break {
                None
            } else {
                let x = horizontal.as_mut().map_or(Some(t), |x| x.value(t));
                x.zip(vertical.value(t)).map(|(x, y)| [x, y])
            };
            if let Some(last) = previous {
                let mut safe = point.is_some()
                    && !run.is_empty()
                    && (connected
                        || vertical.continuous(last, t, 5)
                            && horizontal.as_ref().is_none_or(|x| x.continuous(last, t, 5)));
                if safe {
                    if let (Some(x), Some(end)) = (&mut horizontal, point) {
                        let n = run.len();
                        let budget = extra.min(per_interval);
                        let mut remaining = budget;
                        safe = Refinement {
                            x,
                            y: &mut vertical,
                            remaining: &mut remaining,
                        }
                        .insert(&mut run, last, t, end, 8)
                        .is_some();
                        extra -= budget - remaining;
                        if !safe {
                            run.truncate(n);
                        }
                    }
                }
                if !safe {
                    result.omitted_intervals += 1;
                    finish(&mut run, &mut result.paths);
                }
            }
            if let Some(point) = point {
                run.push(point);
            }
            previous = Some(t);
        }
        finish(&mut run, &mut result.paths);
        left = right;
    }
    result
}
