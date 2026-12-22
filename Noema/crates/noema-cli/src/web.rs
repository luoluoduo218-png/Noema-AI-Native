use super::*;
use base64::{engine::general_purpose::STANDARD, Engine};
use tiny_http::{Header, Method, Response, Server};
const PLAYER: &str = include_str!("../web/player.html");
const WASM: &[u8] = include_bytes!("../web/player.wasm");
fn html(ir: &ResolvedScene, config: serde_json::Value) -> Result<String> {
    let data = serde_json::to_vec(&json!({"ir":ir,"parameter":config,"previewFps":PREVIEW_FPS}))
        .map_err(|e| fail(e.to_string()))?;
    Ok(PLAYER
        .replace("__NOEMA_PAYLOAD__", &STANDARD.encode(data))
        .replace("__NOEMA_WASM__", &STANDARD.encode(WASM)))
}
pub fn export(ir: &ResolvedScene, p: &Path) -> Result<()> {
    save(p, html(ir, serde_json::Value::Null)?.as_bytes())
}

/// Identify a literal or catalogue matrix declaration, preserving all later dependent
/// declarations and assertions. The editor only offers single-line declarations.
fn parameter(source: &str, scene: &SemanticScene) -> Option<(String, usize, Vec<Vec<f64>>)> {
    for (n, line) in source.lines().enumerate() {
        let Some(rest) = line.trim_start().strip_prefix("mat ") else {
            continue;
        };
        let (id, rhs) = rest.split_once('=')?;
        let id = id.trim();
        if !rhs.trim().starts_with('[') && !rhs.trim().starts_with("nice_matrix_2x2(") {
            continue;
        }
        if let Some(Entity {
            value: Value::Matrix(m),
            ..
        }) = scene.world.get(id)
        {
            if m.len() == 2 && m.iter().all(|r| r.len() == 2) {
                return Some((id.into(), n, m.clone()));
            }
        }
    }
    None
}
fn edited(source: &str, info: &(String, usize, Vec<Vec<f64>>), value: f64) -> String {
    let mut m = info.2.clone();
    m[0][0] = value;
    let mut lines: Vec<String> = source.lines().map(str::to_owned).collect();
    let suffix = lines[info.1]
        .split("//")
        .next()
        .unwrap()
        .split_once("@role")
        .map_or(String::new(), |(_, s)| format!(" @role{s}"));
    lines[info.1] = format!(
        "mat {} = [[{},{}],[{},{}]]{}",
        info.0, m[0][0], m[0][1], m[1][0], m[1][1], suffix
    );
    lines.join("\n")
}
pub fn serve(path: &Path, port: u16) -> Result<()> {
    let source = read(path)?;
    let scene = noema_dsl::parse(&source)?;
    let ir = solve(&scene, &BTreeMap::new())?;
    let info = parameter(&source, &scene);
    let config = info
        .as_ref()
        .map(|(name, _, m)| json!({"name":name,"value":m[0][0],"min":m[0][0]-1.,"max":m[0][0]+1.}))
        .unwrap_or_default();
    let page = html(&ir, config)?;
    let server = Server::http(("127.0.0.1", port)).map_err(|e| fail(e.to_string()))?;
    eprintln!("http://{}", server.server_addr());
    // A paused client can block on a large response. Keep the other
    // local player tabs and matrix requests independent of that connection.
    std::thread::scope(|scope| {
        let receive = || {
            for req in server.incoming_requests() {
                let (code, kind, body) = match (req.method(), req.url()) {
                    (&Method::Get, "/") => {
                        (200, "text/html; charset=utf-8", page.as_bytes().to_vec())
                    }
                    (&Method::Get, u) if u.starts_with("/scene?value=") => {
                        let result = (|| {
                            let info = info.as_ref().ok_or_else(|| fail("no editable matrix"))?;
                            let v = u["/scene?value=".len()..]
                                .parse::<f64>()
                                .map_err(|_| fail("invalid parameter"))?;
                            if !v.is_finite() || (v - info.2[0][0]).abs() > 1.000001 {
                                return Err(fail("parameter outside editor range"));
                            }
                            let scene = noema_dsl::parse(&edited(&source, info, v))?;
                            serde_json::to_vec(&solve(&scene, &BTreeMap::new())?)
                                .map_err(|e| fail(e.to_string()))
                        })();
                        match result {
                            Ok(body) => (200, "application/json", body),
                            Err(e) => (
                                422,
                                "application/json",
                                serde_json::to_vec(&e).unwrap_or_default(),
                            ),
                        }
                    }
                    _ => (404, "text/plain", b"Not found".to_vec()),
                };
                let hdr = Header::from_bytes("Content-Type", kind).unwrap();
                let _ = req.respond(
                    Response::from_data(body)
                        .with_status_code(code)
                        .with_header(hdr),
                );
            }
        };
        for _ in 0..3 {
            scope.spawn(receive);
        }
        receive();
    });
    Ok(())
}
