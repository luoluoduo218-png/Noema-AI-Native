fn derivation(p: &mut Page, q: f64) {
    for j in 1..=7 {
        let a = (q * 1.45 - j as f64 * 0.042).clamp(0., 1.);
        let y = j as f64 * 129. - 10.;
        let u = ease(3. * a);
        let v = ease(3. * a - 1.);
        let w = ease(3. * a - 2.);
        let c = [B, G, Y, V, R, W, L][j - 1];
        let tag = |s: &str| s.replace("INDEX", &j.to_string());
        p.text(&tag("@u_(INDEX)"), 133., y, 46., 146., c);
        p.text("@=", 288., y, 42., 66., W);
        p.text(
            &tag("@b_(INDEX)"),
            405. + 114. * u,
            y - 32. * (a * PI).sin(),
            45.,
            139.,
            c,
        );
        p.text(&tag("@sin(INDEX pi x)"), 759. + 85. * u, y, 41., 261., G);
        p.text(
            &tag("@e^(-lambda_(INDEX) t)"),
            1199.,
            y,
            45.,
            345.,
            fade(Y, 1. - v),
        );
        p.text(
            &tag("@e^(-INDEX^2 pi^2 t)"),
            1199. + 55. * w,
            y,
            44.,
            345.,
            fade(Y, v),
        );
        p.text("@mat(1,0;0,1)", 1648., y, 36., 230., fade(B, 1. - u));
        p.text("@mat(0,-1;1,0)", 1648., y, 36., 230., fade(V, u * (1. - w)));
        p.text("@mat(-1,0;0,-1)", 1648., y, 36., 230., fade(G, w));
        p.line([73., y + 62.], [1847., y + 62.], D, 1.);
    }
}
