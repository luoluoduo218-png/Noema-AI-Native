impl Page {
    fn scene(&mut self, id: &str, n: usize, t: f64) {
        let q = t / 5.;
        let a = Instant::now();
        match id {
            "A" => self.chain(5, n, q, 1., 1., false),
            "C" => self.surface(n, q * 0.28, TAU * q, 0.83, 1., false, false),
            "F" => self.image(n, 0, q, false),
            "B" => {
                let v = pts(n - 1, |x| {
                    [
                        120. + 1680. * x,
                        540. + 260. * (TAU * (x * 6. + q)).sin()
                            + 95. * (TAU * (x * 29. - q * 4.)).cos(),
                    ]
                });
                self.math = a.elapsed().as_secs_f64();
                self.poly(v, T, 3.)
            }
            "D" => {
                for i in 0..n {
                    let r = 420. * ((i as f64 + 0.5) / n as f64).sqrt();
                    let th = i as f64 * 2.3999632297 + TAU * q * (2. - r / 420.);
                    self.dot(
                        [960. + r * th.cos(), 540. + r * th.sin()],
                        1.8,
                        if i % 2 == 0 { B } else { T },
                    )
                }
            }
            "G" => {
                let cols = ((n as f64 * 1.8).sqrt().ceil()) as usize;
                let rows = n.div_ceil(cols);
                let w = 1800. / cols as f64;
                let h = 900. / rows as f64;
                for i in 0..n {
                    let x = 60. + (i % cols) as f64 * w;
                    let y = 90. + (i / cols) as f64 * h;
                    let theta = TAU * q + i as f64;
                    let p = [
                        x + w * (0.25 + 0.18 * theta.cos()),
                        y + h * (0.55 + 0.33 * theta.sin()),
                    ];
                    self.dot(p, 5., Y);
                    self.poly(
                        vec![
                            p,
                            [x + w * 0.45, y + 0.26 * h],
                            [x + w * 0.52, y + 0.26 * h],
                        ],
                        T,
                        1.5,
                    );
                    self.num(x + w * 0.74, y + h * 0.26, 22., W, format!("{:03}", i + 1))
                }
            }
            "E" => {
                let k = s(q * 4.);
                let l = s(q * 4. - 1.);
                let m = s(q * 4. - 2.);
                let z = s(q * 4. - 3.);
                for j in 0..5 {
                    let y = 160. + 185. * j as f64;
                    let left = ["$z", "$c_(n)", "$z_(N)(t)", "$u_(n)", "$v"][j];
                    let next = ["$cos theta", "$c_(-n)", "$z_(N)(t)", "$u_(m n)", "$v^T"][j];
                    self.txt(270., y, 42., fade(B, 1. - m), left);
                    self.txt(270., y, 42., fade(B, m), next);
                    self.txt(445., y, 40., W, "$=");
                    for i in 0..3 {
                        let f = [
                            ["$cos theta", "$+ i sin theta", "$= e^(i theta)"],
                            ["$integral_0^1", "$z(t) e^(-i 2 pi n t)", "$dif t"],
                            ["$sum_(k=-N)^N", "$c_(k)", "$e^(i 2 pi k t)"],
                            ["$b_(n)", "$sin(n pi x)", "$e^(-alpha n^2 pi^2 t)"],
                            ["$mat(a,b;c,d)", "$mat(x;y)", "$= mat(a x+b y;c x+d y)"],
                        ][j][i];

                        let x = 685. + i as f64 * 414. + (1. - i as f64) * 86. * (k - z);
                        let yy = y + (i as f64 - 1.) * 48. * (l - m);
                        let color = [Y, T, V][i];
                        self.fit(x, yy, 42., fade(color, 1. - m), f, 308.);
                        self.fit(
                            x,
                            yy,
                            42.,
                            fade(color, m),
                            [
                                ["$e^(i theta)", "$- i sin theta", ""],
                                ["$integral_0^1", "$z(t) e^(i 2 pi n t)", "$dif t"],
                                ["$sum_(n=-N)^N", "$c_(n)", "$e^(i 2 pi n t)"],
                                [
                                    "$b_(m n)",
                                    "$sin(m pi x) sin(n pi y)",
                                    "$e^(-alpha (m^2+n^2)pi^2 t)",
                                ],
                                ["$mat(x,y)", "$mat(a,c;b,d)", "$= mat(a x+b y,c x+d y)"],
                            ][j][i],
                            280.,
                        )
                    }
                }
            }
            _ => self.film(id, n, t),
        }
    }
}
