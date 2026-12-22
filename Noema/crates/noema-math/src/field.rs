use crate::Expr;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// A scalar field compiled once, with named coordinates and captured parameters.
/// Derivatives are constructed analytically, and only evaluated at the requested point.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FieldKernel {
    variables: Vec<String>,
    expression: Expr,
    gradient: Vec<Expr>,
    parameters: BTreeMap<String, f64>,
}

impl FieldKernel {
    pub fn new(
        variables: &[String],
        expression: &str,
        parameters: &BTreeMap<String, f64>,
    ) -> Result<Self, String> {
        if !(1..=4).contains(&variables.len())
            || variables.iter().any(|name| name.is_empty())
            || variables.iter().collect::<BTreeSet<_>>().len() != variables.len()
        {
            return Err("a field needs one to four distinct coordinates".into());
        }
        fn collect<'a>(value: &'a Expr, used: &mut BTreeSet<&'a str>) {
            match value {
                Expr::Number(_) => {}
                Expr::Symbol(name) => {
                    used.insert(name);
                }
                Expr::Binary(_, left, right) => {
                    collect(left, used);
                    collect(right, used);
                }
                Expr::Call(_, argument) => collect(argument, used),
            }
        }
        let expression = Expr::parse(expression)?;
        let mut used = BTreeSet::new();
        collect(&expression, &mut used);
        let mut captured = BTreeMap::new();
        for name in used {
            if !variables.iter().any(|coordinate| coordinate == name) {
                let value = parameters
                    .get(name)
                    .copied()
                    .filter(|value| value.is_finite())
                    .ok_or_else(|| format!("unknown field parameter '{name}'"))?;
                captured.insert(name.to_owned(), value);
            }
        }
        let gradient = variables
            .iter()
            .map(|axis| expression.derivative(axis))
            .collect();
        Ok(Self {
            variables: variables.to_vec(),
            expression,
            gradient,
            parameters: captured,
        })
    }

    pub fn expression(&self) -> String {
        self.expression.to_string()
    }

    pub fn parameters(&self) -> &BTreeMap<String, f64> {
        &self.parameters
    }

    /// Return a reusable Laplacian expression in the field's Euclidean coordinates.
    pub fn laplacian_expression(&self) -> String {
        self.variables
            .iter()
            .zip(&self.gradient)
            .map(|(axis, derivative)| derivative.derivative(axis).to_string())
            .collect::<Vec<_>>()
            .join(" + ")
    }

    fn bindings(
        &self,
        point: &[f64],
        overrides: Option<&BTreeMap<String, f64>>,
    ) -> Result<BTreeMap<String, f64>, String> {
        if point.len() != self.variables.len() || point.iter().any(|x| !x.is_finite()) {
            return Err("field point dimension or coordinates are invalid".into());
        }
        let mut bindings = self.parameters.clone();
        if let Some(overrides) = overrides {
            for (id, value) in &mut bindings {
                if let Some(replacement) = overrides.get(id).filter(|value| value.is_finite()) {
                    *value = *replacement;
                }
            }
        }
        bindings.extend(self.variables.iter().cloned().zip(point.iter().copied()));
        Ok(bindings)
    }

    pub fn evaluate(&self, point: &[f64]) -> Result<f64, String> {
        self.expression.eval(&self.bindings(point, None)?)
    }

    pub fn evaluate_with(
        &self,
        point: &[f64],
        overrides: &BTreeMap<String, f64>,
    ) -> Result<f64, String> {
        self.expression
            .eval(&self.bindings(point, Some(overrides))?)
    }

    pub fn curve_component(
        &self,
        overrides: &BTreeMap<String, f64>,
    ) -> Result<crate::CurveComponent<'_>, String> {
        let bindings = self.bindings(&[0.], Some(overrides))?;
        Ok(crate::CurveComponent::new(
            &self.expression,
            &self.variables[0],
            bindings,
        ))
    }

    pub fn gradient(&self, point: &[f64]) -> Result<Vec<f64>, String> {
        self.evaluate_gradient(&self.bindings(point, None)?)
    }

    pub fn gradient_with(
        &self,
        point: &[f64],
        overrides: &BTreeMap<String, f64>,
    ) -> Result<Vec<f64>, String> {
        self.evaluate_gradient(&self.bindings(point, Some(overrides))?)
    }

    fn evaluate_gradient(&self, values: &BTreeMap<String, f64>) -> Result<Vec<f64>, String> {
        self.gradient
            .iter()
            .map(|derivative| derivative.eval(values))
            .collect()
    }

    pub fn laplacian(&self, point: &[f64]) -> Result<f64, String> {
        let values = self.bindings(point, None)?;
        let mut sum = 0.0;
        for (axis, derivative) in self.variables.iter().zip(&self.gradient) {
            sum += derivative.derivative(axis).eval(&values)?;
        }
        if sum.is_finite() {
            Ok(sum)
        } else {
            Err("non-finite Laplacian".into())
        }
    }

    /// Integrate parallel Newtonian test-particle trajectories. A finite spatial gradient
    /// supplies acceleration -grad(Phi). This is a weak-field teaching proxy for geodesics.
    pub fn parallel_trajectories(
        &self,
        count: usize,
        strength: f64,
    ) -> Result<Vec<Vec<[f64; 2]>>, String> {
        if self.variables.len() != 2 || !(1..=24).contains(&count) || !strength.is_finite() {
            return Err(
                "parallel trajectories need a 2D field, 1 to 24 paths, and finite strength".into(),
            );
        }

        let motion = |state: [f64; 4]| -> Result<[f64; 4], String> {
            let bindings = self.bindings(&state[..2], None)?;
            Ok([
                state[2],
                state[3],
                -strength * self.gradient[0].eval(&bindings)?,
                -strength * self.gradient[1].eval(&bindings)?,
            ])
        };
        const STEPS: usize = 72;
        let h = 1.0 / STEPS as f64;
        let advance = |state: [f64; 4], k: [f64; 4], step: f64| {
            std::array::from_fn(|i| state[i] + step * k[i])
        };
        (0..count)
            .map(|index| {
                let spread = if count == 1 {
                    0.0
                } else {
                    2.4 * index as f64 / (count - 1) as f64 - 1.2
                };
                let mut state = [-2.6, spread, 5.2, 0.0];
                let mut points = Vec::with_capacity(STEPS + 1);
                points.push([state[0], state[1]]);
                for _ in 0..STEPS {
                    let k1 = motion(state)?;
                    let k2 = motion(advance(state, k1, h * 0.5))?;
                    let k3 = motion(advance(state, k2, h * 0.5))?;
                    let k4 = motion(advance(state, k3, h))?;
                    state = std::array::from_fn(|i| {
                        state[i] + h * (k1[i] + 2.0 * k2[i] + 2.0 * k3[i] + k4[i]) / 6.0
                    });
                    if state.iter().any(|value| !value.is_finite()) {
                        return Err("trajectory left the finite domain".into());
                    }
                    points.push([state[0], state[1]]);
                }
                Ok(points)
            })
            .collect()
    }
}
