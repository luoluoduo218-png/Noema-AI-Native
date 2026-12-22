//! Paired backend frames for Phase 0 harness 3.
use noema_ir::{eval, verify, ResolvedScene};
use noema_render::{save_png, CpuRenderer, GpuRenderer, RendererBackend};
use serde_json::json;
use std::{fs, path::PathBuf, time::Instant};

fn run() -> Result<(), String> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if args.len() != 5 {
        return Err(
            "usage: noema-render-samples <resolved.json> <out-dir> <count:1..200> <width> <height>"
                .into(),
        );
    }
    let number = |i: usize| {
        args[i]
            .to_str()
            .and_then(|s| s.parse::<u32>().ok())
            .filter(|v| *v > 0)
            .ok_or("expected a positive integer")
    };
    let n = number(2)?;
    let w = number(3)?;
    let h = number(4)?;
    if n > 200 {
        return Err("sample count exceeds 200".into());
    }
    let mut ir: ResolvedScene =
        serde_json::from_slice(&fs::read(&args[0]).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
    verify(&mut ir).map_err(|e| e.message)?;
    let out = PathBuf::from(&args[1]);
    for name in ["cpu", "gpu"] {
        fs::create_dir_all(out.join(name)).map_err(|e| e.to_string())?;
    }
    let len = (w as usize)
        .checked_mul(h as usize)
        .and_then(|x| x.checked_mul(4))
        .ok_or("frame too large")?;
    let mut buf = vec![0; len];
    let init = Instant::now();
    let cpu = CpuRenderer::new(&ir);
    let gpu = GpuRenderer::new(&ir)?;
    let init_ms = init.elapsed().as_secs_f64() * 1000.;
    let mut rows = Vec::new();
    for i in 0..n {
        let time = ir.duration * i as f64 / n as f64;
        let frame = eval(&ir, time);
        let filename = format!("{i:04}.png");
        let start = Instant::now();
        cpu.render_frame(&frame, w, h, &mut buf)?;
        let cpu_ms = start.elapsed().as_secs_f64() * 1000.;
        save_png(&buf, w, h, &out.join("cpu").join(&filename))?;
        let start = Instant::now();
        gpu.render_frame(&frame, w, h, &mut buf)?;
        let gpu_ms = start.elapsed().as_secs_f64() * 1000.;
        save_png(&buf, w, h, &out.join("gpu").join(&filename))?;
        rows.push(json!({"frame":i,"time":time,"cpu_ms":cpu_ms,"gpu_readback_ms":gpu_ms}));
    }
    let data = json!({"scene":ir.name,"hash":ir.content_hash,"adapter":gpu.adapter_name(),"architecture":std::env::consts::ARCH,"os":std::env::consts::OS,"width":w,"height":h,"backend_init_ms":init_ms,"frames":rows});
    fs::write(
        out.join("measurements.json"),
        serde_json::to_vec_pretty(&data).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}
fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(1);
    }
}
