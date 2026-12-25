//! One bounded recovery for actual interpolation failures. The regular mesh,
//! equations, sampling frequency and renderer are untouched on the fast path.
use super::*;

impl Stage {
    // Exact binary coordinates stay in the checked report. Never expose this
    // internal representation as an author option or in the preview.
    pub(in super::super) fn mesh_plan(&self) -> Option<serde_json::Value> {
        (!self.columns.is_empty()).then(|| {
            serde_json::json!({
                "columns":self.columns.iter().map(|x|x.to_bits()).collect::<Vec<_>>(),
                "limit":self.limit.to_bits()
            })
        })
    }
    pub(super) fn replay(p: &Patch, saved: &serde_json::Value) -> R<Self> {
        let n = p.grid.unwrap_or(97);
        let points = saved["columns"]
            .as_array()
            .filter(|a| a.len() == n && (9..=257).contains(&n))
            .ok_or("invalid column count")?;
        let columns = points
            .iter()
            .map(|x| x.as_u64().map(f64::from_bits).ok_or("invalid knot"))
            .collect::<Result<Vec<_>, _>>()?;
        let limit = saved["limit"]
            .as_u64()
            .map(f64::from_bits)
            .ok_or("missing interpolation limit")?;
        if p.scalar.is_some()
            || !limit.is_finite()
            || limit <= 0.
            || columns[0] != 0.
            || columns[n - 1] != 1.
            || columns
                .windows(2)
                .any(|w| !(w[0] < w[1] && w[1] - w[0] <= 1.500001 / (n - 1) as f64))
        {
            return Err("invalid mesh plan".into());
        }
        let mut stage = Self::build(p, columns)?;
        if limit > stage.limit {
            return Err("mesh interpolation limit changed".into());
        }
        stage.limit = limit;
        Ok(stage)
    }
    fn redistributed_columns(&self) -> R<Vec<f64>> {
        if !self.columns.is_empty() || !self.tints.is_empty() {
            return Err("cannot redistribute a scalar or previously repaired mesh".into());
        }
        let cells = self.n - 1;
        // Linear interpolation error scales with curvature times step squared.
        // Use the worst row in each column, and cap the widest interval.
        let mut weights = vec![0_f64; cells];
        for row in self.points.chunks_exact(self.n) {
            for (j, v) in row.windows(3).enumerate() {
                for d in 0..3 {
                    let bend = (v[0][d] - 2. * v[1][d] + v[2][d]).abs();
                    weights[j] = weights[j].max(bend);
                    weights[j + 1] = weights[j + 1].max(bend);
                }
            }
        }
        weights.iter_mut().for_each(|w| *w = libm::sqrt(*w));
        let mean = weights.iter().sum::<f64>() / cells as f64;
        if mean <= 0. || !mean.is_finite() {
            return Err(DRIFT.into());
        }
        // The baseline keeps flat areas sampled at >= 2/3 the original rate.
        for w in &mut weights {
            *w += 2. * mean;
        }
        let step = weights.iter().sum::<f64>() / cells as f64;
        let mut columns = Vec::with_capacity(self.n);
        columns.push(0.);
        let (mut i, mut prefix) = (0, 0.);
        for k in 1..cells {
            let target = k as f64 * step;
            while i + 1 < cells && prefix + weights[i] < target {
                prefix += weights[i];
                i += 1;
            }
            columns.push((i as f64 + (target - prefix) / weights[i]) / cells as f64);
        }
        columns.push(1.);
        if columns
            .windows(2)
            .any(|w| !(w[0] < w[1] && w[1] - w[0] <= 1.500001 / cells as f64))
        {
            return Err(DRIFT.into());
        }
        Ok(columns)
    }
    pub(super) fn redistribute(&self, p: &Patch) -> R<Self> {
        let knots = self.redistributed_columns()?;
        let mut candidate = Stage::build(p, knots)?;
        candidate.limit = candidate.limit.min(self.limit);
        if let (Some(prev), Some(next)) = (&self.decision, &candidate.decision) {
            if next.probe_risk_samples > prev.probe_risk_samples
                || next.section_risk_samples > prev.section_risk_samples
            {
                return Err("redistribution increases camera occlusion risk".into());
            }
        }
        // Cover old vertices, old midpoints and every new midpoint. Re-evaluate
        // the original equations and the analytic marker, without rasterization.
        let cells = self.n - 1;
        let original = (0..=2 * cells).map(|i| i as f64 / (2 * cells) as f64);
        let revised = candidate
            .columns
            .windows(2)
            .map(|pair| (pair[0] + pair[1]) * 0.5);
        for s in original.chain(revised) {
            let at = coord(self.domain, s);
            candidate.section(&candidate.measure_at(at)?, |_| {})?;
        }
        Ok(candidate)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn mesh_budget_and_error_limit_survive_replay() {
        let p: Patch = serde_json::from_value(serde_json::json!({
            "xyz":["u","v","u^5"],"u":[0,1],"v":[0,1],"grid":33
        }))
        .unwrap();
        let stage = Stage::new(&p).unwrap();
        let balanced = stage.redistribute(&p).unwrap();
        assert_eq!(stage.scratch(), balanced.scratch());
        assert!(balanced.limit <= stage.limit);
        let mut plan = balanced.mesh_plan().unwrap();
        let restored = Stage::replay(&p, &plan).unwrap();
        assert_eq!(restored.points, balanced.points);
        assert_eq!(
            restored.measure(0.64).unwrap(),
            stage.measure(0.64).unwrap()
        );
        plan["columns"][2] = plan["columns"][1].clone();
        assert!(Stage::replay(&p, &plan).is_err());
    }
}
