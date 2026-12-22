//! Exercise the installed protocol at the process boundary, including stdout framing.
use serde_json::{json, Value};
use std::{
    fs,
    io::{BufRead, BufReader, Write},
    path::Path,
    process::{Child, ChildStdout, Command, Stdio},
};

struct Client {
    server: Child,
    reader: BufReader<ChildStdout>,
    id: usize,
}

impl Client {
    fn new(args: &[&str]) -> Self {
        let mut server = Command::new(env!("CARGO_BIN_EXE_noema"))
            .arg("mcp")
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let reader = BufReader::new(server.stdout.take().unwrap());
        let mut c = Self {
            server,
            reader,
            id: 0,
        };
        let init = c.request(
            "initialize",
            json!({
                "protocolVersion":"2025-11-25","capabilities":{},
                "clientInfo":{"name":"noema-test","version":"1"}
            }),
        );
        assert_eq!(init["serverInfo"]["name"], "noema");
        c.send(json!({"jsonrpc":"2.0","method":"notifications/initialized"}));
        c
    }
    fn send(&mut self, v: Value) {
        writeln!(self.server.stdin.as_mut().unwrap(), "{v}").unwrap();
    }
    fn request(&mut self, name: &str, params: Value) -> Value {
        self.id += 1;
        self.send(json!({"jsonrpc":"2.0","id":self.id,"method":name,"params":params}));
        let mut line = String::new();
        self.reader.read_line(&mut line).unwrap();
        let mut v: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(v["id"], self.id);
        assert!(v.get("error").is_none(), "{v}");
        v["result"].take()
    }
    fn call(&mut self, name: &str, args: Value) -> Value {
        self.request("tools/call", json!({"name":name,"arguments":args}))
    }
}
impl Drop for Client {
    fn drop(&mut self) {
        drop(self.server.stdin.take());
        let _ = self.server.wait();
    }
}

#[test]
fn inline_compile_diagnostics_image_check_and_numeric_claims() {
    let mut c = Client::new(&[]);
    let tools = c.request("tools/list", json!({}));
    assert!(tools["tools"]
        .as_array()
        .unwrap()
        .iter()
        .any(|t| t["name"] == "storyboard"));
    let err = c.call("compile", json!({"source":"bad DSL"}));
    assert_eq!(err["isError"], true);
    assert!(err["structuredContent"]["code"].is_string());
    let src = c.call("guide", json!({"topic":"eigenvector"}));
    let compiled = c.call("compile", json!({"source":src["content"][0]["text"]}));
    let id = compiled["structuredContent"]["scene_id"].as_str().unwrap();
    let brief = c.call(
        "compile",
        json!({"source":src["content"][0]["text"],"brief":true}),
    );
    assert_eq!(brief["structuredContent"]["scene_id"], id);
    assert_eq!(brief["structuredContent"]["compiled"], true);
    assert!(brief["structuredContent"].get("beats").is_none());
    let plan = c.call("guide", json!({"topic":"plan"}));
    let plan: Value = serde_json::from_str(plan["content"][0]["text"].as_str().unwrap()).unwrap();
    let v = c.call("evidence", json!({"scene_id":id,"plan":plan}));
    assert_eq!(v["structuredContent"]["reports"][0]["passed"], true, "{v}");
    let mut invalid = plan.clone();
    invalid["goals"][0]["entity"] = json!("absent");
    let failed = c.call("evidence", json!({"scene_id":id,"plan":invalid}));
    assert_eq!(failed["structuredContent"]["reports"][0]["passed"], false);
    let check = c.call("check", json!({"scene_id":id}));
    assert_eq!(check["structuredContent"]["passed"], true);
    for (name, expected) in [("l1", true), ("l2", false)] {
        let pair = c.call(
            "eigenpair",
            json!({"scene_id":id,"matrix":"A","vector":"e1","eigenvalue":name}),
        );
        assert_eq!(pair["structuredContent"]["verified"], expected);
    }
    let frame = c.call("frame", json!({"scene_id":id,"frame":330,"select":["e1"]}));
    assert_eq!(frame["structuredContent"]["time"], 5.5);
    assert_eq!(
        frame["structuredContent"]["scene_hash"],
        compiled["structuredContent"]["scene_hash"]
    );
    assert_eq!(frame["content"][1]["mimeType"], "image/png");
    assert!(frame["content"][1]["data"]
        .as_str()
        .unwrap()
        .starts_with("iVBOR"));
    for args in [
        json!({"scene_id":id,"time":1,"frame":1}),
        json!({"scene_id":id,"time":9999}),
        json!({"scene_id":"expired","frame":1}),
    ] {
        assert_eq!(c.call("frame", args)["isError"], true);
    }
    assert_eq!(
        c.call("compile", json!({"path":"examples/eigenvector.noema"}))["isError"],
        true
    );
    assert_eq!(c.call("export", json!({"scene_id":id}))["isError"], true);
}

#[test]
fn bounded_paths_and_new_exports_from_immutable_snapshot() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("Lessons");
    fs::create_dir(&root).unwrap();
    let src = include_str!("../../../skills/noema-pedagogy/examples/secant-sweep.noema");
    fs::write(dir.path().join("outside.noema"), src).unwrap();
    fs::write(root.join("a.txt"), src).unwrap();
    fs::write(root.join("a.noema"), src).unwrap();
    let path = root.to_str().unwrap();
    let mut c = Client::new(&["--root", path, "--output-dir", path]);
    for f in ["../outside.noema", "a.txt"] {
        assert_eq!(c.call("compile", json!({"path":f}))["isError"], true);
    }
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink("../outside.noema", root.join("link.noema")).unwrap();
        assert_eq!(
            c.call("compile", json!({"path":"link.noema"}))["isError"],
            true
        );
    }
    let compiled = c.call("compile", json!({"path":"a.noema"}));
    let id = compiled["structuredContent"]["scene_id"].as_str().unwrap();
    fs::write(root.join("a.noema"), "changed").unwrap();
    let mut previous = String::new();
    for _ in 0..2 {
        let export = c.call("export", json!({"scene_id":id}));
        let file = export["structuredContent"]["source"].as_str().unwrap();
        assert!(Path::new(file).starts_with(root.canonicalize().unwrap()));
        assert_ne!(previous, file);
        assert_eq!(fs::read_to_string(file).unwrap(), src);
        previous = file.into();
    }
    assert_eq!(fs::read_to_string(root.join("a.noema")).unwrap(), "changed");
}

#[test]
fn repair_protects_original_and_counts_attempts() {
    let mut c = Client::new(&[]);
    let head = r#"dsl_version = "0.2"
scene "Split" {
 world { vec a = [1,0] vec b = [0,1] }
"#;
    let original = format!(
        r#"{head}
 beat crowded (template: full_canvas_stage, phrasing: Settle) {{
    slot.canvas: [a,b]
    seq {{
      cue left {{ focus([@a], backdrop: dim) }}
      cue right {{ focus([@b], backdrop: dim) }}
    }}
 }}
}}"#
    );
    let candidate = format!(
        r#"{head}
 beat one (template: full_canvas_stage, phrasing: Setup) {{
    slot.canvas: [a]
    cue left {{ focus([@a], backdrop: dim) }}
 }}
 beat two (template: full_canvas_stage, phrasing: Settle) {{
    slot.canvas: [b]
    cue right {{ focus([@b], backdrop: dim) }}
 }}
}}"#
    );
    let mut attempt = |source: &str| {
        c.call("repair",json!({"original":original,"candidate":source,"beat":"crowded","children":["one","two"]}))["structuredContent"].take()
    };
    let bad = attempt(&candidate.replace("focus([@b], backdrop: dim)", ""));
    assert_eq!(bad["code"], "E_REPAIR_SCOPE", "{bad}");
    let ok = attempt(&candidate);
    assert_eq!(ok["round"], 2, "{ok}");
    assert_eq!(ok["visible_peak"], json!({"before":2,"after":1}));
    assert_eq!(attempt(&candidate)["code"], "E_SKILL_CIRCUIT_OPEN");
}

#[test]
fn edits_reports_boards_and_named_subtitles() {
    let dir = tempfile::tempdir().unwrap();
    let mut c = Client::new(&["--output-dir", dir.path().to_str().unwrap()]);
    let guide = c.call("guide", json!({}));
    let caps = &guide["structuredContent"]["capabilities"];
    assert_eq!(caps["incremental_compile"], true);
    assert!(caps["tools"]["compile"]
        .as_array()
        .unwrap()
        .contains(&json!("patch")));
    let src = r#"dsl_version="0.2" scene "Example" {
     world { param u:f64=1 as "u" vec v=[1,2] vec w=[2,1] }
     beat one (phrasing:Settle) {slot.canvas:[v,w] caption:"Start" cue a {sweep(@u,to:2)}}
     beat two (phrasing:Settle) {slot.canvas:[v,w] caption:"Compare" cue b {pulse(@v)}}
     beat three (phrasing:Settle) {slot.canvas:[v,w] caption:"End" cue c {pulse(@w)}}
    }"#;
    let bad = src.replace("as \"u\"", "as \"x = sin(t)\"");
    let err = c.call("compile", json!({"source":bad}));
    let d = &err["structuredContent"];
    assert_eq!(d["code"], "E_ALIAS_RELATION", "{err}");
    assert_eq!(d["line"], 2);
    assert_eq!(d["metrics"]["entity"], "u");
    let edit = &d["metrics"]["edit"];
    let mut corrected = bad.clone();
    corrected.replace_range(
        edit["start_byte"].as_u64().unwrap() as usize..edit["end_byte"].as_u64().unwrap() as usize,
        edit["replace"].as_str().unwrap(),
    );
    assert!(noema_dsl::parse(&corrected).is_ok());
    let quick = c.call("compile", json!({"source":src,"mode":"fast"}));
    assert_eq!(quick["structuredContent"]["parsed"], true, "{quick}");
    assert!(quick["structuredContent"].get("scene_id").is_none());
    let first = c.call("compile", json!({"source":src,"mode":"layout"}));
    let id = &first["structuredContent"]["scene_id"];
    assert!(id.is_string(), "{first}");
    let ambiguous = c.call(
        "compile",
        json!({"patch":{"scene_id":id,"find":"beat","replace":"bad"}}),
    );
    assert_eq!(ambiguous["isError"], true);
    let patch=c.call("compile",json!({"patch":{"scene_id":id,"find":"Compare","replace":"Contrast"},"mode":"layout","brief":true}));
    let next = &patch["structuredContent"];
    assert_eq!(next["incremental"]["rebuilt"], json!(["two"]), "{patch}");
    assert!(next["layout"]["reused"].as_array().unwrap().len() >= 1);
    let new_id = &next["scene_id"];
    let fresh = c.call("check", json!({"scene_id":new_id,"fresh":true}));
    assert_eq!(
        next["layout"]["report"],
        fresh["structuredContent"]["report"]
    );
    let local = c.call("check", json!({"scene_id":new_id,"beat":"two"}));
    assert_eq!(local["structuredContent"]["scope"], "beat");
    assert_eq!(local["structuredContent"]["reused"], json!(["two"]));
    let old = c.call("check", json!({"scene_id":id}));
    assert_eq!(
        old["structuredContent"]["report"],
        first["structuredContent"]["layout"]["report"]
    );
    for mode in ["auto", "transitions", "extrema", "contacts"] {
        let mut args = json!({"scene_id":new_id,"selection":mode});
        if mode == "contacts" {
            args["pair"] = json!(["v", "w"]);
        }
        let result = c.call("storyboard", args);
        assert!(
            result["structuredContent"]["total"].as_u64().unwrap() > 0,
            "{mode}"
        );
        assert_eq!(result["content"][1]["mimeType"], "image/png");
    }
    for bad in ["../out", "/tmp/out", "a/b", "."] {
        assert_eq!(
            c.call("export", json!({"scene_id":new_id,"name":bad}))["isError"],
            true
        );
    }
    let opts = json!({"scene_id":new_id,"name":"Trial","srt":true});
    let exported = c.call("export", opts.clone());
    let srt = fs::read_to_string(exported["structuredContent"]["srt"].as_str().unwrap()).unwrap();
    assert!(srt.starts_with("1\n00:00:00,000 --> ") && srt.contains("Contrast"));
    assert_eq!(c.call("export", opts)["isError"], true);
}

fn production_project() -> Value {
    json!({"fps":10,"width":320,"workers":2,"require_evidence":true,"chapters":[
 {"id":"a","component":{"kind":"rotation"},"seconds":1,"checks":[{"at":0.5,"metric":"re","value":-1,"tolerance":0.00001}]},
 {"id":"b","component":{"kind":"image","grid":2,"pixels":[1,0,0,1],"radius":[0,2]},"seconds":1,"checks":[{"at":0,"metric":"rms","value":0.5,"tolerance":0.00001}]}]})
}
#[test]
fn production_restart_patch_and_invalidation() {
    let out = tempfile::tempdir().unwrap();
    let args = ["--output-dir", out.path().to_str().unwrap()];
    let mut c = Client::new(&args);
    let guide = c.call("guide", json!({}));
    for key in ["build", "submit", "review", "patch", "status"] {
        assert!(guide["structuredContent"]["capabilities"]["tools"][key].is_array())
    }
    let b = c.call("build", json!({"project":production_project()}));
    let b = &b["structuredContent"];
    assert_eq!(b["status"], "done", "{b}");
    assert_eq!(b["frames"], 20);
    assert!(b.to_string().len() < 220);
    let id = &b["job_id"];
    assert!(id.is_string());
    drop(c);
    let mut c = Client::new(&args);
    let list = c.call("status", json!({"action":"list"}));
    assert_eq!(&list["structuredContent"]["jobs"][0]["job_id"], id);
    let s = c.call("review", json!({"job_id":id}));
    assert_eq!(
        s["content"][1]["type"], "image",
        "{}",
        s["structuredContent"]
    );
    let mut ch = production_project()["chapters"][0].take();
    ch["title"] = json!("Reverse rotation");
    ch["component"]["turns"] = json!(-1.);
    let patch = c.call("patch", json!({"job_id":id,"chapter":"a","replacement":ch}));
    assert_eq!(patch["structuredContent"]["reused"], 1, "{patch}");
    assert_ne!(&patch["structuredContent"]["job_id"], id);
    let file = out.path().join(id.as_str().unwrap()).join("proof-1.png");
    fs::write(file, b"bad cache").unwrap();
    let patch = c.call("patch", json!({"job_id":id,"chapter":"a","replacement":ch}));
    assert_eq!(patch["structuredContent"]["reused"], 0);
    ch["checks"][0]["value"] = json!(2.);
    let patch = c.call("patch", json!({"job_id":id,"chapter":"a","replacement":ch}));
    assert_eq!(patch["isError"], true, "{patch}");
    assert_eq!(patch["structuredContent"]["status"], "failed");
    assert_eq!(
        c.call("status", json!({"job_id":"../bad"}))["isError"],
        true
    );
}
#[test]
fn production_cancel_resume_and_protect_evidence() {
    let out = tempfile::tempdir().unwrap();
    let args = ["--output-dir", out.path().to_str().unwrap()];
    let mut c = Client::new(&args);
    let s = c.call(
        "submit",
        json!({"project":production_project(),"video":false}),
    );
    let id = s["structuredContent"]["job_id"].clone();
    assert!(id.is_string(), "{s}");
    let cancel = c.call(
        "status",
        json!({"job_id":id,"action":"cancel","wait_seconds":15}),
    );
    let status = &cancel["structuredContent"]["status"];
    assert!(status == "cancelled" || status == "done", "{cancel}");
    let done = c.call(
        "status",
        json!({"job_id":id,"action":"resume","wait_seconds":15}),
    );
    assert_eq!(done["structuredContent"]["status"], "done", "{done}");
    let r=c.call("build",json!({"project":{"require_evidence":true,"chapters":[{"id":"x","component":{"kind":"rotation"}}]}}));
    assert_eq!(r["isError"], true);
    let r = c.call(
        "build",
        json!({"source":include_str!("../../../examples/calculus-sweep.noema")}),
    );
    assert_eq!(r["structuredContent"]["unverified"], 1, "{r}");
    let s=c.call("patch",json!({"job_id":r["structuredContent"]["job_id"],"chapter":"lesson","find":"dx","replace":"a"}));
    assert_eq!(s["isError"], true);
}
#[test]
fn production_wait_and_detached_video() {
    if std::process::Command::new("ffmpeg")
        .arg("-version")
        .output()
        .is_err()
    {
        return;
    }
    let out = tempfile::tempdir().unwrap();
    let args = ["--output-dir", out.path().to_str().unwrap()];
    let mut c = Client::new(&args);
    let s = c.call("submit", json!({"project":production_project()}));
    drop(c);
    let mut c = Client::new(&args);
    let r = c.call(
        "status",
        json!({"job_id":s["structuredContent"]["job_id"],"wait_seconds":30,"detail":"diagnostic"}),
    );
    let b = &r["structuredContent"];
    assert_eq!(b["status"], "done", "{r}");
    assert_eq!(b["decoded"]["frames"], 20);
    assert!(Path::new(b["video"].as_str().unwrap()).is_file());
}

#[test]
fn production_files_are_bounded_and_reproducible() {
    let out = tempfile::tempdir().unwrap();
    let root = tempfile::tempdir().unwrap();
    let base = root.path();
    let mut c = Client::new(&[
        "--output-dir",
        out.path().to_str().unwrap(),
        "--root",
        base.to_str().unwrap(),
    ]);
    let quick = c.call("guide", json!({"topic":"quick"}));
    assert_eq!(quick["structuredContent"]["production_api"], "production-1");
    assert_eq!(quick["structuredContent"]["restart_required"], false);
    let source = c.call("guide", json!({"topic":"eigenvector"}));
    fs::write(
        base.join("a.noema"),
        source["content"][0]["text"].as_str().unwrap(),
    )
    .unwrap();
    let plan = c.call("guide", json!({"topic":"plan"}));
    let mut plan: Value =
        serde_json::from_str(plan["content"][0]["text"].as_str().unwrap()).unwrap();
    fs::write(base.join("a.plan.json"), plan.to_string()).unwrap();
    let mut png = tiny_skia::Pixmap::new(4, 4).unwrap();
    png.fill(tiny_skia::Color::WHITE);
    png.save_png(base.join("file.png")).unwrap();
    let project = json!({"require_evidence":true,"components":{"photo":{"kind":"image","png":"file.png","radius":[0,3]}},
 "chapters":[{"id":"one","path":"a.noema","plan_path":"a.plan.json"},{"id":"two","component":"photo","checks":[{"at":0,"metric":"rms","value":0,"tolerance":1e-9}]}]});
    fs::write(base.join("p.noema.json"), project.to_string()).unwrap();
    let a = c.call("build", json!({"path":"p.noema.json"}));
    let a = &a["structuredContent"];
    assert_eq!(a["status"], "done", "{a}");
    fs::remove_file(base.join("file.png")).unwrap();
    plan["goals"][0]["entity"] = json!("absent");
    fs::write(base.join("a.plan.json"), plan.to_string()).unwrap();
    let b = c.call("build", json!({"job_id":a["job_id"]}));
    assert_eq!(b["structuredContent"]["reused"], 2);
    let f = c.call(
        "build",
        json!({"video":true,"project":{"chapters":[project["chapters"][0]]}}),
    );
    let f = &f["structuredContent"];
    assert_eq!(f["status"], "failed", "{f}");
    assert_eq!(f["failed_chapter"], "one");
    assert!(f.get("video").is_none());
    let r = c.call("review", json!({"job_id":f["job_id"]}));
    assert_eq!(r["structuredContent"]["risk_chapter"], "one");
    assert_eq!(r["content"][1]["type"], "image");
    let other = out.path().join("a.noema");
    fs::write(&other, "bad").unwrap();
    let r = c.call(
        "build",
        json!({"project":{"chapters":[{"id":"bad","path":other}]}}),
    );
    assert_eq!(r["isError"], true);
    assert!(r["structuredContent"]["job_id"].is_null());
}

#[test]
fn compact_examples_run_with_bundled_checks_and_support_local_edits() {
    let out = tempfile::tempdir().unwrap();
    let mut c = Client::new(&["--compact", "--output-dir", out.path().to_str().unwrap()]);
    let mut names: Vec<_> = c.request("tools/list", json!({}))["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v["name"].as_str().unwrap().to_owned())
        .collect();
    names.sort();
    assert_eq!(names, ["edit", "inspect", "make"]);
    for name in ["eigenvector", "stretch", "two-trials", "secant"] {
        let result = c.call("make", json!({"example":name}));
        let s = &result["structuredContent"];
        assert_eq!(s["status"], "done", "{name}: {s}");
        assert_eq!(s["unverified"], 0);
        assert_eq!(result["content"].as_array().unwrap().len(), 1);
        assert!(s.get("chapters").is_none() && s.get("video").is_none());
        if name != "secant" {
            continue;
        }
        let edit = c.call(
            "edit",
            json!({"job_id":s["job_id"],"find":"From secant to tangent","replace":"Zooming in"}),
        );
        let changed = &edit["structuredContent"];
        assert_eq!(changed["status"], "done", "{changed}");
        assert_ne!(changed["job_id"], s["job_id"]);
        assert_eq!(changed["unverified"], 0);
        let preview = c.call("inspect", json!({"job_id":changed["job_id"],"image":true}));
        assert_eq!(preview["content"][1]["type"], "image");
        let original = c.call("make", json!({"job_id":s["job_id"]}));
        assert_eq!(original["structuredContent"]["reused"], 1);
    }
    assert_eq!(
        c.call("make", json!({"example":"stretch","source":"invalid"}))["isError"],
        true
    );
}

#[test]
fn compact_native_edits_reuse_siblings_and_preserve_assertions() {
    let out = tempfile::tempdir().unwrap();
    let mut c = Client::new(&["--compact", "--output-dir", out.path().to_str().unwrap()]);
    let result = c.call("make",json!({"project":{"chapters":[
        {"id":"orbit","component":{"kind":"rotation"},"checks":[{"metric":"re","at":0,"value":1,"tolerance":1e-8}]},
        {"id":"other","component":{"kind":"rotation"}}
    ]}}));
    let id = &result["structuredContent"]["job_id"];
    let edit = c.call(
        "edit",
        json!({"job_id":id,"chapter":"orbit","set":{"turns":2,"title":"Second turn"}}),
    );
    assert_eq!(edit["structuredContent"]["reused"], 1, "{edit}");
    assert_eq!(edit["structuredContent"]["unverified"], 1);
    let bad = c.call(
        "edit",
        json!({"job_id":id,"chapter":"orbit","set":{"phase":1.5}}),
    );
    assert_eq!(bad["structuredContent"]["status"], "failed", "{bad}");
    assert_eq!(bad["structuredContent"]["failed_chapter"], "orbit");
    for fields in [
        json!({"checks":[]}),
        json!({"kind":"signal"}),
        json!({"unknown":true}),
    ] {
        assert_eq!(
            c.call("edit", json!({"job_id":id,"chapter":"orbit","set":fields}))["isError"],
            true
        );
    }
}

#[test]
fn compact_repairs_only_available_caption_slack() {
    let out = tempfile::tempdir().unwrap();
    let mut c = Client::new(&["--compact", "--output-dir", out.path().to_str().unwrap()]);
    let source = r#"dsl_version = "0.2"
scene "Caption budget" {
  world { vec v = [1, 1] }
  beat first (template: full_canvas_stage) {
    slot.canvas: [v]
    caption: "123456789012345678901234"
    seq {
      cue one (duration: range(0.2s, 1s, pref: 0.4s)) {}
      cue two (duration: range(0.2s, 1s, pref: 0.4s)) {}
    }
  }
}"#;
    let strict = c.call("make", json!({"source":source,"auto_repair":false}));
    let error = &strict["structuredContent"]["error"];
    assert_eq!(error["code"], "E_TIME_INFEASIBLE", "{strict}");
    assert_eq!(error["metrics"]["required_seconds"], 1.5);
    let ok = c.call("make", json!({"source":source}));
    assert_eq!(ok["structuredContent"]["repaired"], 1, "{ok}");
    let details = c.call(
        "inspect",
        json!({"job_id":ok["structuredContent"]["job_id"],"full":true}),
    );
    let chapter = &details["structuredContent"]["chapters"][0];
    assert_eq!(chapter["duration"], 1.5, "{details}");
    assert_eq!(
        chapter["verification"]["repair"]["timing"][0]["beat"],
        "first"
    );
    let impossible = c.call(
        "make",
        json!({"source":source.replace("1s, pref","0.6s, pref")}),
    );
    let failure = &impossible["structuredContent"];
    assert_eq!(failure["status"], "failed", "{impossible}");
    assert_eq!(failure["error"]["metrics"]["maximum_seconds"], 1.2);
    let bound = source.replace("0.4s)) {}", "0.4s), narration_span: opt(\"audio\")) {}");
    let anchored = c.call("make", json!({"source":bound}));
    assert_eq!(
        anchored["structuredContent"]["error"]["code"], "E_TIME_INFEASIBLE",
        "{anchored}"
    );
}

#[test]
fn compact_independent_renders_verify_cached_clips_and_check_new_goals() {
    if Command::new("ffmpeg").arg("-version").output().is_err() {
        return;
    }
    let out = tempfile::tempdir().unwrap();
    let mut c = Client::new(&["--compact", "--output-dir", out.path().to_str().unwrap()]);
    let mut request = json!({"video":true,"width":320,"fps":10,"project":{"chapters":[
        {"id":"a","seconds":1,"component":{"kind":"rotation"},"checks":[{"metric":"re","at":0,"value":1,"tolerance":1e-8}]}
    ]}});
    let first = c.call("make", request.clone());
    assert_eq!(first["structuredContent"]["status"], "done", "{first}");
    let clip = |r: &Value| {
        out.path()
            .join(r["structuredContent"]["job_id"].as_str().unwrap())
            .join("part-0.mp4")
    };
    let stream = |r: &Value| {
        let state: Value =
            serde_json::from_slice(&fs::read(clip(r).with_file_name("state.json")).unwrap())
                .unwrap();
        state["chapters"][0]["stream"].clone()
    };
    let metrics = stream(&first);
    assert_eq!(metrics["frames"], 10);
    assert!(metrics["workers"].as_u64().unwrap() >= 1);
    assert!(metrics["rgba_bytes"].as_u64().unwrap() <= 256 << 20);
    let bytes = fs::read(clip(&first)).unwrap();
    let second = c.call("make", request.clone());
    assert_eq!(second["structuredContent"]["reused_video"], 1, "{second}");
    assert!(stream(&second).is_null());
    assert_eq!(bytes, fs::read(clip(&second)).unwrap());
    for result in [&first, &second] {
        fs::write(clip(result), b"corrupt").unwrap();
    }
    let repaired = c.call("make", request.clone());
    assert_eq!(
        repaired["structuredContent"]["status"], "done",
        "{repaired}"
    );
    assert!(repaired["structuredContent"]["reused_video"].is_null());
    assert_eq!(fs::read(clip(&repaired)).unwrap(), bytes);
    request["project"]["chapters"][0]["checks"][0]["value"] = json!(0);
    let rejected = c.call("make", request.clone());
    assert_eq!(
        rejected["structuredContent"]["status"], "failed",
        "{rejected}"
    );
    assert!(!clip(&rejected).exists());
    request["project"]["chapters"][0]["checks"][0]["value"] = json!(1);
    request["width"] = json!(640);
    request["background"] = json!(true);
    let resized = c.call("make", request);
    let status = c.call(
        "inspect",
        json!({"job_id":resized["structuredContent"]["job_id"],"wait_seconds":30,"full":true}),
    );
    let state = &status["structuredContent"];
    assert_eq!(state["status"], "done", "{status}");
    assert!(state["reused_video"].is_null());
    assert_eq!(state["decoded"]["frames"], 10);
}

#[test]
fn compact_repairs_only_an_unambiguous_markdown_wrapper() {
    let out = tempfile::tempdir().unwrap();
    let mut c = Client::new(&["--compact", "--output-dir", out.path().to_str().unwrap()]);
    let src = include_str!("../../../skills/noema-pedagogy/examples/secant-sweep.noema");
    let fence = format!("```noema\r\n{src}\r\n```");
    let ok = c.call("make", json!({"source":fence}));
    assert_eq!(ok["structuredContent"]["repaired"], 1, "{ok}");
    for args in [
        json!({"source":fence,"auto_repair":false}),
        json!({"source":format!("Preface\n{fence}")}),
        json!({"source":format!("{fence}\n{fence}")}),
        json!({"source":fence.replace("3.125","999")}),
    ] {
        let failed = c.call("make", args);
        assert_eq!(failed["structuredContent"]["status"], "failed", "{failed}");
        assert!(failed["structuredContent"]["video"].is_null());
    }
}

#[test]
fn sketches_save_editable_source_and_preserve_explicit_goals() {
    let out = tempfile::tempdir().unwrap();
    let mut client = Client::new(&["--compact", "--output-dir", out.path().to_str().unwrap()]);
    let call = client.call(
        "make",
        json!({"sketch":{"plot":"x^2","sweep":[0,2],"expect":4,"caption":"Follow the curve."}}),
    );
    let job = &call["structuredContent"];
    assert_eq!(job["status"], "done", "{job}");
    assert_eq!(job["unverified"], 0);
    assert_eq!(job["frames"], 180);
    assert!(job.get("source").is_none() && job.get("plan").is_none());
    let folder = out.path().join(job["job_id"].as_str().unwrap());
    let source = fs::read_to_string(folder.join("source-0.noema")).unwrap();
    let plan: Value =
        serde_json::from_slice(&fs::read(folder.join("plan-0.plan.json")).unwrap()).unwrap();
    assert_eq!(plan["goals"].as_array().unwrap().len(), 3);
    let again = client.call("make", json!({"source":source,"plan":plan}));
    let second = out
        .path()
        .join(again["structuredContent"]["job_id"].as_str().unwrap());
    let report = |p: &Path| -> Value {
        serde_json::from_slice(&fs::read(p.join("report-0.json")).unwrap()).unwrap()
    };
    assert_eq!(report(&folder)["hash"], report(&second)["hash"]);
    let edit = client.call(
        "edit",
        json!({"job_id":job["job_id"],"set":{"seconds":4,"caption":"The new caption."}}),
    );
    assert_eq!(edit["structuredContent"]["frames"], 150, "{edit}");
    assert_eq!(
        fs::read_to_string(folder.join("source-0.noema")).unwrap(),
        source
    );
    let failed = client.call("edit", json!({"job_id":job["job_id"],"set":{"plot":"x^3"}}));
    assert_eq!(failed["structuredContent"]["status"], "failed", "{failed}");
    let erase = client.call(
        "edit",
        json!({"job_id":job["job_id"],"set":{"expect":null}}),
    );
    assert_eq!(erase["isError"], true);
    let repeat = client.call("make", json!({"job_id":job["job_id"]}));
    assert_eq!(repeat["structuredContent"]["reused"], 1, "{repeat}");
    let copy = out
        .path()
        .join(repeat["structuredContent"]["job_id"].as_str().unwrap());
    assert_eq!(
        fs::read_to_string(copy.join("source-0.noema")).unwrap(),
        source
    );
}

#[test]
fn sketches_accept_parametric_and_secant_motion_and_reject_bad_inputs() {
    let out = tempfile::tempdir().unwrap();
    let mut client = Client::new(&["--compact", "--output-dir", out.path().to_str().unwrap()]);
    let check = client.call(
        "make",
        json!({"project":{"require_evidence":true,"fps":12,"chapters":[
            {"id":"slope","sketch":{"plot":"0.5*x^2","at":1,"sweep":[1.5,0.02],"expect":1.01}},
            {"id":"path","sketch":{"plot":["cos(t)","sin(2*t)"],"sweep":[std::f64::consts::PI,0],"expect":0}}
        ]}}),
    );
    let s = &check["structuredContent"];
    assert_eq!(s["status"], "done", "{s}");
    assert_eq!(s["unverified"], 0);
    for sketch in [
        json!({"plot":"x^2","sweep":[-1,1],"at":0}),
        json!({"plot":"x^2","sweep":[1,1]}),
        json!({"plot":"x","sweep":[0,2],"x":[0,1]}),
        json!({"plot":"x","sweep":[0,2],"step":0}),
        json!({"plot":"1/x","sweep":[-1,1]}),
        json!({"plot":"x } beat bad {","sweep":[0,1]}),
        json!({"plot":"x","sweep":[0,1],"extra":true}),
        json!({"plot":["t","t^2"],"sweep":[0,1],"at":1}),
    ] {
        let bad = client.call("make", json!({"sketch":sketch}));
        assert_eq!(
            bad["structuredContent"]["error"]["code"], "E_SKETCH",
            "{bad}"
        );
    }
    let mixed = client.call(
        "make",
        json!({"sketch":{"plot":"x","sweep":[0,1]},"source":"bad"}),
    );
    assert_eq!(mixed["isError"], true);
}

#[test]
fn single_video_preserves_chapter_markers_on_first_export_and_after_rename() {
    if Command::new("ffmpeg").arg("-version").output().is_err() {
        return;
    }
    let out = tempfile::tempdir().unwrap();
    let mut c = Client::new(&["--compact", "--output-dir", out.path().to_str().unwrap()]);
    for (i, id) in ["original", "renamed"].into_iter().enumerate() {
        let reply = c.call(
            "make",
            json!({"video":true,"width":320,"fps":12,
            "project":{"chapters":[{"id":id,"sketch":{"plot":"x^2","sweep":[0,2],"expect":4}}]}}),
        );
        let job = &reply["structuredContent"];
        assert_eq!(job["status"], "done", "{reply}");
        let dir = out.path().join(job["job_id"].as_str().unwrap());
        let movie = dir.join("movie.mp4");
        if i == 0 {
            assert_eq!(
                fs::read(&movie).unwrap(),
                fs::read(dir.join("part-0.mp4")).unwrap()
            );
        } else {
            assert_eq!(job["reused_video"], 1);
        }
        let metadata = Command::new("ffmpeg")
            .args(["-v", "error", "-i"])
            .arg(&movie)
            .args(["-f", "ffmetadata", "-"])
            .output()
            .unwrap();
        let text = String::from_utf8(metadata.stdout).unwrap();
        assert!(metadata.status.success());
        assert_eq!(text.matches("[CHAPTER]").count(), 1, "{text}");
        assert!(
            text.lines().any(|line| line == format!("title={id}")),
            "{text}"
        );
        // MP4 timescales may change on remux. Check six seconds in either timebase.
        let number = |prefix: &str| {
            text.lines()
                .find_map(|l| l.strip_prefix(prefix))
                .unwrap()
                .parse::<u64>()
                .unwrap()
        };
        assert_eq!(number("START="), 0);
        assert_eq!(number("END="), 6 * number("TIMEBASE=1/"));
    }
}

#[test]
fn full_server_builds_and_patches_sketch_without_resending_source() {
    let out = tempfile::tempdir().unwrap();
    let mut c = Client::new(&["--output-dir", out.path().to_str().unwrap()]);
    let first = c.call(
        "build",
        json!({"project":{"sketch":{"plot":"x^2","sweep":[0,2],"expect":4}}}),
    );
    let job = &first["structuredContent"];
    assert_eq!(job["status"], "done", "{first}");
    let edit = c.call(
        "patch",
        json!({"job_id":job["job_id"],"chapter":"lesson","set":{"seconds":2}}),
    );
    assert_eq!(edit["structuredContent"]["frames"], 90, "{edit}");
    assert_eq!(edit["structuredContent"]["unverified"], 0, "{edit}");
}

#[test]
fn authoring_batch_forks_once_preserving_targets_and_local_checks() {
    let out = tempfile::tempdir().unwrap();
    let mut client = Client::new(&["--output-dir", out.path().to_str().unwrap()]);
    let res = client.call(
        "build",
        json!({"project":{"width":320,"fps":8,"require_evidence":true,"chapters":[
            {"id":"a","kind":"rotation","seconds":1,"checks":[[0,"re",1,1e-10]]},
            {"id":"b","from":"a","set":{"turns":2}},
            {"id":"c","plot":"x^2","sweep":[0,2],"expect":4}
        ]}}),
    );
    let first = &res["structuredContent"];
    assert_eq!(first["status"], "done", "{res}");
    assert_eq!(first["unverified"], 0);
    let job = &first["job_id"];
    let read = |id: &Value| -> Value {
        serde_json::from_slice(
            &fs::read(out.path().join(id.as_str().unwrap()).join("project.json")).unwrap(),
        )
        .unwrap()
    };
    let old = read(job);
    assert_eq!(old["chapters"][0]["checks"], old["chapters"][1]["checks"]);
    assert_eq!(old["chapters"][1]["component"]["turns"], 2.);
    let mut compact = Client::new(&["--compact", "--output-dir", out.path().to_str().unwrap()]);
    let edited = compact.call(
        "edit",
        json!({"job_id":job,"changes":{"a":{"caption":"Rotate"},"c":{"seconds":2}}}),
    );
    let new = &edited["structuredContent"]["job_id"];
    assert_eq!(edited["structuredContent"]["reused"], 1, "{edited}");
    assert_eq!(read(new)["chapters"][2]["sketch"]["expect"], 4);
    assert_eq!(read(job), old);
    for changes in [
        json!({"a":{"seconds":2},"missing":{"seconds":3}}),
        json!({"a":{"checks":[]}}),
        json!({"c":{"expect":5}}),
        json!({}),
    ] {
        let count = fs::read_dir(out.path()).unwrap().count();
        let bad = client.call("patch", json!({"job_id":job,"changes":changes}));
        assert_eq!(bad["isError"], true, "{bad}");
        assert_eq!(fs::read_dir(out.path()).unwrap().count(), count);
    }
    let broken = client.call(
        "patch",
        json!({"job_id":job,"changes":{"a":{"phase":1.5},"b":{"turns":-2}}}),
    );
    let failed = &broken["structuredContent"];
    assert_eq!(failed["failed_chapter"], "a", "{failed}");
    let check = client.call("status", json!({"job_id":failed["job_id"],"chapter":"a"}));
    assert_eq!(check["isError"], true, "{check}");
    assert!(check["structuredContent"]["chapter"]["error"]["message"]
        .as_str()
        .unwrap()
        .contains("actual"));
    let subset = compact.call("inspect", json!({"job_id":new,"chapter":"b"}));
    assert_eq!(
        subset["structuredContent"]["chapter"]["math"], "passed",
        "{subset}"
    );
    assert!(subset["structuredContent"].get("chapters").is_none());
    assert_eq!(subset["content"].as_array().unwrap().len(), 1);
}

#[test]
fn authoring_formula_is_identical_to_explicit_data_and_rejects_invalid_math() {
    let out = tempfile::tempdir().unwrap();
    let mut c = Client::new(&["--output-dir", out.path().to_str().unwrap()]);
    let make = |c: &mut Client, component: Value| {
        c.call("build",json!({"project":{"width":320,"fps":5,"chapters":[{"id":"one","component":component,"seconds":1}]}}))
    };
    for (kind, key) in [("surface", "heights"), ("image", "pixels")] {
        let mut dense = json!({"kind":kind,"grid":8});
        if kind == "image" {
            dense["radius"] = json!([0, 4]);
        }
        let mut formula = dense.clone();
        formula[key] = json!({"expr":"(x+y)/2","x":[0,1],"y":[0,1]});
        dense[key] = json!((0..64)
            .map(|i| ((i % 8) as f64 / 7. + (i / 8) as f64 / 7.) / 2.)
            .collect::<Vec<_>>());
        let a = make(&mut c, dense);
        let b = make(&mut c, formula.clone());
        let load = |r: &Value| {
            assert_eq!(r["structuredContent"]["status"], "done", "{r}");
            fs::read(
                out.path()
                    .join(r["structuredContent"]["job_id"].as_str().unwrap())
                    .join("proof-0.png"),
            )
            .unwrap()
        };
        assert!(load(&a) == load(&b), "sampling mismatch");
        for expr in ["sqrt(-1)", "x+missing", "1/0", "2", "x; bogus"] {
            formula[key]["expr"] = json!(expr);
            let bad = make(&mut c, formula.clone());
            assert_eq!(bad["isError"], true, "{bad}");
        }
    }
}

#[test]
fn authoring_variants_and_dsl_edits_are_simultaneous_and_unambiguous() {
    let dir = tempfile::tempdir().unwrap();
    let mut c = Client::new(&["--output-dir", dir.path().to_str().unwrap()]);
    let src = include_str!("../../../examples/probability.noema");
    let source = src.replacen("scene \"", "scene \"seedAlpha seedBeta ", 1);
    let a=c.call("build",json!({"project":{"chapters":[{"id":"x","source":source},{"id":"y","from":"x","set":[["seedAlpha","seedBeta"],["seedBeta","new"]]}]}}));
    assert_eq!(a["structuredContent"]["status"], "done", "{a}");
    let job = &a["structuredContent"]["job_id"];
    let path = dir.path().join(job.as_str().unwrap()).join("project.json");
    let copy: Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
    assert!(copy["chapters"][1]["source"]
        .as_str()
        .unwrap()
        .contains("seedBeta new "));
    for ops in [
        json!([["seedAlpha", ""], ["Alpha", ""]]),
        json!([["no_such_name", "q"]]),
        json!([["seed", "q"]]),
        json!([]),
    ] {
        assert_eq!(
            c.call("patch", json!({"job_id":job,"changes":{"x":ops}}))["isError"],
            true
        );
    }
}

#[test]
fn authoring_sibling_plan_is_explicit_required_rooted_and_persisted() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().to_str().unwrap();
    let mut c = Client::new(&["--root", root, "--output-dir", root]);
    let src = c.call("guide", json!({"topic":"eigenvector"}));
    let plan = c.call("guide", json!({"topic":"plan"}));
    let path = dir.path().join("example.plan.json");
    fs::write(
        dir.path().join("example.noema"),
        src["content"][0]["text"].as_str().unwrap(),
    )
    .unwrap();
    let args = json!({"path":"example.noema","plan":true});
    assert_eq!(c.call("build", args.clone())["isError"], true);
    fs::write(&path, "null").unwrap();
    let mut compact = Client::new(&["--compact", "--root", root, "--output-dir", root]);
    assert_eq!(compact.call("make", args.clone())["isError"], true);
    assert_eq!(
        c.call("build", args.clone())["isError"],
        true,
        "an explicit plan cannot be silently discarded"
    );
    fs::write(&path, plan["content"][0]["text"].as_str().unwrap()).unwrap();
    let job = c.call("build", args);
    let meta = &job["structuredContent"];
    assert_eq!(meta["status"], "done", "{job}");
    assert_eq!(meta["unverified"], 0);
    assert!(meta.get("completed").is_none());
    let manifest = dir
        .path()
        .join(meta["job_id"].as_str().unwrap())
        .join("project.json");
    let snapshot: Value = serde_json::from_slice(&fs::read(manifest).unwrap()).unwrap();
    assert!(snapshot["chapters"][0]["plan"]["goals"].is_array());
    let multiple = c.call(
        "build",
        json!({"project":{"chapters":[{"id":"a","path":"example.noema","plan":true}]}}),
    );
    assert_eq!(multiple["structuredContent"]["unverified"], 0);
    assert_eq!(c.call("build",json!({"project":{"chapters":[{"id":"a","path":"example.noema","plan":true,"plan_path":"example.plan.json"}]}}))["isError"],true);
    fs::remove_file(path).unwrap();
    let again = c.call("build", json!({"job_id":meta["job_id"]}));
    assert_eq!(again["structuredContent"]["unverified"], 0, "{again}");
}

#[test]
fn authoring_guide_gives_a_small_discoverable_path_on_both_servers() {
    let dir = tempfile::tempdir().unwrap();
    for compact in [false, true] {
        let mut args = vec!["--output-dir", dir.path().to_str().unwrap()];
        if compact {
            args.push("--compact")
        }
        let mut c = Client::new(&args);
        let reply = c.call(
            if compact { "inspect" } else { "guide" },
            json!({"topic":"author"}),
        );
        let guide = reply["content"][0]["text"].as_str().unwrap();
        assert!(
            guide.contains("changes") && guide.contains("expr") && guide.len() < 1300,
            "{guide}"
        );
        let tools = c.request("tools/list", json!({}));
        for t in tools["tools"].as_array().unwrap() {
            let schema = &t["inputSchema"];
            assert_eq!(schema["type"], "object");
            assert_eq!(schema["additionalProperties"], false);
            assert!(schema.get("$defs").is_none(), "{}", t["name"]);
        }
    }
}
