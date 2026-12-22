use noema_math::{
    spectral::{fft, Fft2Plan},
    Complex as C,
};

#[test]
fn rectangular_transforms_match_reference_rows_and_columns_and_are_reusable() {
    for (w, h) in [(1, 1), (8, 4), (2, 16), (8, 8)] {
        let forward = Fft2Plan::new([w, h], false).unwrap();
        let inverse = Fft2Plan::new([w, h], true).unwrap();
        for off in [0., 0.23] {
            let source: Vec<_> = (0..w * h).map(|i| C::cis(0.73 * i as f64 + off)).collect();
            let mut a = source.clone();
            let mut b = source.clone();
            forward.apply(&mut a).unwrap();
            for row in b.chunks_exact_mut(w) {
                fft(row, false).unwrap()
            }
            for x in 0..w {
                let mut col: Vec<_> = b.chunks_exact(w).map(|r| r[x]).collect();
                fft(&mut col, false).unwrap();
                for (r, c) in b.chunks_exact_mut(w).zip(col) {
                    r[x] = c
                }
            }
            for (x, y) in a.iter().zip(&b) {
                assert_eq!([x.re, x.im], [y.re, y.im])
            }
            inverse.apply(&mut a).unwrap();
            assert!(a
                .iter()
                .zip(source)
                .all(|(&x, y)| (x + y.scale(-1.)).magnitude() < 1e-12));
        }
        assert!(forward.apply(&mut []).is_err());
        assert!(forward
            .apply(&mut vec![
                C {
                    re: f64::NAN,
                    im: 0.
                };
                w * h
            ])
            .is_err());
    }
    for size in [[0, 2], [8, 3], [1 << (usize::BITS - 1), 2]] {
        assert!(Fft2Plan::new(size, true).is_err());
    }
}
