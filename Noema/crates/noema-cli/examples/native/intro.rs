use noema_cli::native::{Canvas, Frame, Image, Labels, Measurements, PointBatch, Sampling, View};

fn position(f: &Frame<'_>) -> Result<f64, String> {
    Ok(f.param("start")? + f.param("distance")? * f.q)
}

pub fn measure(f: &Frame<'_>) -> Result<Measurements, String> {
    Ok(Measurements::from([("x".into(), position(f)?)]))
}

pub fn draw(f: &Frame<'_>, rgba: &mut [u8]) -> Result<Measurements, String> {
    let (labels, sky, stars) = f.resources(|_| {
        let labels =
            Labels::new(&[("point", "P", 36.)], &[])?.with_number("x", 36., 2, true, "m")?;
        let sky = Image::rgba([1, 2], vec![[9, 17, 40, 255], [27, 49, 72, 255]])?;
        let dots = (0..80)
            .map(|i| {
                (
                    [(i * 97 % 1560 + 20) as f64, (i * 37 % 160 + 20) as f64],
                    [196, 220, 255, 150],
                )
            })
            .collect();
        Ok((labels, sky, PointBatch::new(2., dots)?))
    })?;
    let x = position(f)?;
    f.updated();
    let mut scene = Canvas::with_labels(View::fit([0., 1600.], [0., 900.], 0.)?, labels);
    // Screen layers and projected 3D use y-down logical coordinates.
    scene.image([0., 0., 1600., 900.], sky, Sampling::Bilinear);
    scene.points(stars);
    // For a stationary grid, build Surface::new(...) in resources and use
    // scene.fixed_surface(grid)? here. This grid changes with x.
    scene.surface(
        [65, 17],
        |i, j| {
            let (u, v) = (i as f64 * 20., j as f64 * 10.);
            [160. + u, 490. + v + 60. * ((u - x) / 1200.).powi(2), v]
        },
        [63, 164, 198, 255],
    )?;
    // World geometry uses y-up. The number keeps a fixed decimal anchor.
    let ink = [245, 249, 255, 255];
    scene.line([160., 500.], [1440., 500.], ink, 2.);
    scene.point([x, 500.], 14., [252, 218, 56, 255]);
    scene.number("x", x, [800., 760.], ink)?;
    scene.label("point", [x, 500.], ink)?;
    scene.render(f, rgba)?;
    Ok(f.measurements(|| Measurements::from([("x".into(), x)])))
}
