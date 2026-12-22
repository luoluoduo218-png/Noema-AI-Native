use noema_ir::{verify, ResolvedScene};
fn run() -> Result<(), String> {
    let mut args = std::env::args_os().skip(1);
    let file = args
        .next()
        .ok_or("usage: noema-play <resolved.json> [--measure <frames>]")?;
    let mut ir: ResolvedScene =
        serde_json::from_slice(&std::fs::read(file).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
    verify(&mut ir).map_err(|e| e.message)?;
    let height = (960. * ir.viewport[1] / ir.viewport[0]).round() as u32;
    match args.next() {
        None => noema_render::play(ir, 960, height),
        Some(arg) if arg == "--measure" => {
            let frames = args
                .next()
                .and_then(|v| v.into_string().ok())
                .and_then(|v| v.parse::<u32>().ok())
                .ok_or("expected a frame count")?;
            let fps = noema_render::measure_playback(ir, 960, height, frames)?;
            println!(
                "{}",
                serde_json::json!({"window_width":960,"window_height":height,"present_calls":frames,"present_calls_per_second":fps})
            );
            Ok(())
        }
        _ => Err("usage: noema-play <resolved.json> [--measure <frames>]".into()),
    }
}
fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(1);
    }
}
