fn probes() {
    let m = &PATHS[5];
    let mut data = Vec::new();
    for p in &m.path {
        data.extend([p.re, p.im])
    }
    std::fs::write(
        "shared/reference-data/path.f64",
        data.into_iter()
            .flat_map(f64::to_le_bytes)
            .collect::<Vec<_>>(),
    )
    .unwrap();
    let mut f = MOON.f.clone();
    fft2(&mut f, 512, true).unwrap();
    let v = serde_json::json!({
    "euler":(0..40).map(|i|{let a=C::cis(i as f64*0.3);[a.re,a.im]}).collect::<Vec<_>>(),
    "coeff":m.terms[..1000].iter().map(|(k,z)|(*k,z.re,z.im)).collect::<Vec<_>>(),
    "rms":m.terms[1000..].iter().map(|a|a.1.magnitude().powi(2)).sum::<f64>().sqrt(),
    "gibbs":([5,10,20,50,100,500,1000]).map(|n|(n,square(PI/(2.*n as f64),n),rms(n))),
    "wind":([2.,5.,9.]).map(|x|{let p=avg(x);[p.re,p.im]}),
    "convolution":(0..71).map(|k|conv_value(k as f64/10.-3.)).collect::<Vec<_>>(),
    "fft_err":f.iter().zip(&MOON.raw).map(|(a,b)|(a.re-b).abs()).fold(0.,f64::max),
    "heat":([0.,0.01,0.1,0.5,2.]).map(|t|{let a=field(128,t);(t,a.iter().copied().fold(0.,f64::max),a[64*128+64],a.iter().map(|x|x*x).sum::<f64>(),a.iter().enumerate().filter(|(i,_)|i/128==0||i/128==127||i%128==0||i%128==127).map(|(_,v)|v.abs()).fold(0.,f64::max))})
    });
    println!("{v}")
}
