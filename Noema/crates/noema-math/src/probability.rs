//! Reproducible probability kernels. Explicit integer seeds avoid host RNG state.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Default, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SampleLayout {
    #[default]
    Staggered,
    /// Every sample keeps its x coordinate on the number line.
    Strip,
    /// One point per sample. Integer y is its rank in its bin, starting at one.
    /// Bins are centered at k * bin_width, with ties assigned to the higher bin.
    Frequency { bin_width: f64 },
}

pub struct Distribution(Family);

enum Family {
    Normal {
        mean: f64,
        stddev: f64,
    },
    Binomial {
        mass: Vec<f64>,
        cumulative: Vec<f64>,
    },
    Beta {
        alpha: f64,
        beta: f64,
        log_norm: f64,
    },
}

impl Distribution {
    pub fn normal(mean: f64, stddev: f64) -> Result<Self, String> {
        if !mean.is_finite() || !stddev.is_finite() || stddev <= 0.0 {
            return Err(
                "normal requires a finite mean and a positive finite standard deviation".into(),
            );
        }
        Ok(Self(Family::Normal { mean, stddev }))
    }

    pub fn binomial(trials: u32, probability: f64) -> Result<Self, String> {
        if trials > 4096 || !(0.0..=1.0).contains(&probability) {
            return Err(
                "binomial requires an integer trial count in 0..=4096 and probability in [0, 1]"
                    .into(),
            );
        }
        let n = trials as usize;
        let p = probability;
        let q = 1.0 - p;
        let mut mass = vec![0.0; n + 1];
        if p == 0.0 || n == 0 {
            mass[0] = 1.0;
        } else if p == 1.0 {
            mass[n] = 1.0;
        } else {
            // Relative weights grow toward the mode. Starting there avoids
            // underflow when both endpoint probabilities are tiny.
            let mode = (((n + 1) as f64 * p).floor() as usize).min(n);
            mass[mode] = 1.0;
            for k in (0..mode).rev() {
                mass[k] = mass[k + 1] * ((k + 1) as f64 / (n - k) as f64) * (q / p);
            }
            for k in mode + 1..=n {
                mass[k] = mass[k - 1] * ((n - k + 1) as f64 / k as f64) * (p / q);
            }
        }
        let total: f64 = mass.iter().sum();
        let mut partial = 0.0;
        let mut cumulative: Vec<_> = mass
            .iter_mut()
            .map(|weight| {
                *weight /= total;
                partial += *weight;
                partial.min(1.0)
            })
            .collect();
        cumulative[n] = 1.0;
        Ok(Self(Family::Binomial { mass, cumulative }))
    }

    pub fn beta(alpha: f64, beta: f64) -> Result<Self, String> {
        if !(0.0001..=100_000.0).contains(&alpha) || !(0.0001..=100_000.0).contains(&beta) {
            return Err("beta shape parameters must be in [0.0001, 100000]".into());
        }
        let log_norm = libm::lgamma(alpha + beta) - libm::lgamma(alpha) - libm::lgamma(beta);
        Ok(Self(Family::Beta {
            alpha,
            beta,
            log_norm,
        }))
    }

    pub fn histogram_support(&self) -> Option<u32> {
        match &self.0 {
            Family::Binomial { mass, .. } => Some(mass.len() as u32 - 1),
            _ => None,
        }
    }

    pub fn density(&self, x: f64) -> Result<f64, String> {
        if !x.is_finite() {
            return Err("density point must be finite".into());
        }
        let value = match &self.0 {
            Family::Normal { mean, stddev } => {
                let z = (x - mean) / stddev;
                (libm::exp(-0.5 * z * z) * 0.398_942_280_401_432_7) / stddev
            }
            Family::Binomial { mass, .. } => {
                if x < 0.0 || x.fract() != 0.0 {
                    return Ok(0.0);
                }
                mass.get(x as usize).copied().unwrap_or_default()
            }
            Family::Beta {
                alpha,
                beta,
                log_norm,
            } => {
                if !(0.0..=1.0).contains(&x) {
                    return Ok(0.0);
                }
                if x == 0.0 || x == 1.0 {
                    let exponent = if x == 0.0 { *alpha } else { *beta };
                    return match exponent.total_cmp(&1.0) {
                        std::cmp::Ordering::Greater => Ok(0.0),
                        std::cmp::Ordering::Equal => Ok(if x == 0.0 { *beta } else { *alpha }),
                        std::cmp::Ordering::Less => {
                            Err("beta density diverges at this endpoint".into())
                        }
                    };
                }
                let logarithm =
                    log_norm + (alpha - 1.0) * libm::log(x) + (beta - 1.0) * libm::log1p(-x);
                libm::exp(logarithm)
            }
        };
        if value.is_finite() {
            Ok(value)
        } else {
            Err("non-finite probability density".into())
        }
    }

    pub fn sample(&self, count: usize, seed: u64) -> Result<Vec<f64>, String> {
        if !(1..=2048).contains(&count) {
            return Err("sample count must be in 1..=2048".into());
        }
        let mut rng = SplitMix64(seed);
        (0..count)
            .map(|_| {
                let sample = match &self.0 {
                    Family::Normal { mean, stddev } => mean + stddev * rng.normal(),
                    Family::Binomial { cumulative, .. } => {
                        let u = rng.open_unit();
                        cumulative.partition_point(|&x| x <= u) as f64
                    }
                    Family::Beta { alpha, beta, .. } => {
                        let log_ratio = rng.log_gamma(*alpha)? - rng.log_gamma(*beta)?;
                        if log_ratio >= 0.0 {
                            1.0 / (1.0 + libm::exp(-log_ratio))
                        } else {
                            let ratio = libm::exp(log_ratio);
                            ratio / (1.0 + ratio)
                        }
                    }
                };
                if sample.is_finite() {
                    Ok(sample)
                } else {
                    Err("sample does not fit in the finite number range".into())
                }
            })
            .collect()
    }

    pub fn sample_points(&self, count: usize, seed: u64) -> Result<Vec<[f64; 2]>, String> {
        self.sample_layout(count, seed, SampleLayout::Staggered)
    }

    pub fn sample_layout(
        &self,
        count: usize,
        seed: u64,
        layout: SampleLayout,
    ) -> Result<Vec<[f64; 2]>, String> {
        let values = self.sample(count, seed)?;
        let mut bins = BTreeMap::new();
        if let SampleLayout::Frequency { bin_width } = layout {
            if !bin_width.is_finite() || bin_width <= 0. {
                return Err("frequency bin_width must be finite and positive".into());
            }
        }
        values
            .into_iter()
            .enumerate()
            .map(|(i, x)| {
                Ok(match layout {
                    SampleLayout::Staggered => [x, 0.04 + (i % 7) as f64 * 0.042],
                    SampleLayout::Strip => [x, 0.],
                    SampleLayout::Frequency { bin_width } => {
                        let coordinate = x / bin_width;
                        let lower = coordinate.floor();
                        let index = if coordinate - lower >= 0.5 {
                            lower + 1.
                        } else {
                            lower
                        };
                        let center = index * bin_width;
                        if !center.is_finite() || index.abs() > 9_007_199_254_740_991. {
                            return Err(
                                "sample exceeds the representable frequency bin range".into()
                            );
                        }
                        let count = bins.entry(index as i64).or_insert(0usize);
                        *count += 1;
                        [center, *count as f64]
                    }
                })
            })
            .collect()
    }

    pub fn density_paths(
        &self,
        [mut from, mut to]: [f64; 2],
    ) -> Result<Vec<Vec<[f64; 2]>>, String> {
        if !from.is_finite() || !to.is_finite() || from >= to {
            return Err("density interval must be finite and increasing".into());
        }
        if let Some(trials) = self.histogram_support() {
            let first = from.ceil().max(0.);
            let last = to.floor().min(trials as f64);
            if first > last {
                return Err("density interval contains no integer support".into());
            }
            if last - first >= 512. {
                return Err(
                    "density includes over 512 binomial outcomes; use a narrower interval".into(),
                );
            }
            return (first as u32..=last as u32)
                .map(|x| {
                    let x = x as f64;
                    self.density(x).map(|y| vec![[x, 0.], [x, y]])
                })
                .collect();
        }
        let mut open_left = false;
        let mut open_right = false;
        if let Family::Beta { alpha, beta, .. } = &self.0 {
            from = from.max(0.);
            to = to.min(1.);
            if from >= to {
                return Err("density interval does not meet the beta support [0, 1]".into());
            }
            open_left = from == 0. && *alpha < 1.;
            open_right = to == 1. && *beta < 1.;
        }
        let points = (usize::from(open_left)..=160 - usize::from(open_right))
            .map(|i| {
                let u = i as f64 / 160.;
                let x = from * (1. - u) + to * u;
                self.density(x).map(|y| [x, y])
            })
            .collect::<Result<_, _>>()?;
        Ok(vec![points])
    }
}

struct SplitMix64(u64);

impl SplitMix64 {
    fn open_unit(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
        z ^= z >> 31;
        // Sample midpoints of 52-bit buckets. Both endpoints stay excluded.
        ((z >> 12) as f64 + 0.5) / 4_503_599_627_370_496.0
    }

    fn normal(&mut self) -> f64 {
        libm::sqrt(-2.0 * libm::log(self.open_unit()))
            * libm::cos(std::f64::consts::TAU * self.open_unit())
    }

    fn log_gamma(&mut self, shape: f64) -> Result<f64, String> {
        // Marsaglia–Tsang gamma variates with the shape<1 augmentation,
        // retaining logarithms to preserve ratios near a beta endpoint.
        if shape < 1.0 {
            return Ok(self.log_gamma(shape + 1.0)? + libm::log(self.open_unit()) / shape);
        }
        let d = shape - 1.0 / 3.0;
        let c = 1.0 / libm::sqrt(9.0 * d);
        for _ in 0..256 {
            let x = self.normal();
            let root = 1.0 + c * x;
            if root <= 0.0 {
                continue;
            }
            let v = root * root * root;
            let u = self.open_unit();
            if u < 1.0 - 0.0331 * x.powi(4)
                || libm::log(u) < 0.5 * x * x + d * (1.0 - v + libm::log(v))
            {
                return Ok(libm::log(d) + libm::log(v));
            }
        }
        Err("beta sampler did not converge within the iteration budget".into())
    }
}
