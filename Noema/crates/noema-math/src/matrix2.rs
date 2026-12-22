//! Canonical deterministic 2D transform interpolation.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Matrix2(pub [[f64; 2]; 2]);
impl Matrix2 {
    pub const I: Self = Self([[1., 0.], [0., 1.]]);
    pub fn apply(self, p: [f64; 2]) -> [f64; 2] {
        let [a, b] = self.0;
        [a[0] * p[0] + a[1] * p[1], b[0] * p[0] + b[1] * p[1]]
    }
    pub fn multiply(self, b: Self) -> Self {
        let [c, d] = b.0;
        let x = self.apply([c[0], d[0]]);
        let y = self.apply([c[1], d[1]]);
        Self([[x[0], y[0]], [x[1], y[1]]])
    }
    // Polar rotation followed by symmetric stretch keeps positive-determinant
    // endpoints nonsingular, including the 180-degree rotation that linear mixing collapses.
    pub fn from_identity(self, u: f64) -> Self {
        if u <= 0. {
            return Self::I;
        }
        if u >= 1. {
            return self;
        }
        let [[a, b], [c, d]] = self.0;
        let trace = a + d;
        let det = a * d - b * c;
        let discriminant = (a - d) * (a - d) + 4. * b * c;
        // For positive real eigenvalues, (1-u)I+uA never collapses and each
        // eigendirection is preserved throughout the teaching animation.
        if trace > 0. && det > 0. && discriminant >= 0. {
            return Self([[1. + u * (a - 1.), u * b], [u * c, 1. + u * (d - 1.)]]);
        }
        let theta = libm::atan2(c - b, a + d);
        let co = libm::cos(theta);
        let si = libm::sin(theta);
        let s = [
            [co * a + si * c, co * b + si * d],
            [-si * a + co * c, -si * b + co * d],
        ];
        let q = Self([
            [libm::cos(u * theta), -libm::sin(u * theta)],
            [libm::sin(u * theta), libm::cos(u * theta)],
        ]);
        q.multiply(Self([
            [1. + u * (s[0][0] - 1.), u * s[0][1]],
            [u * s[1][0], 1. + u * (s[1][1] - 1.)],
        ]))
    }
}
