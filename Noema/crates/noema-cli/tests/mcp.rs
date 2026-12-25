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

fn production_project() -> Value {
    json!({"fps":10,"width":320,"workers":2,"require_evidence":true,"chapters":[
 {"id":"a","component":{"kind":"rotation"},"seconds":1,"checks":[{"at":0.5,"metric":"re","value":-1,"tolerance":0.00001}]},
 {"id":"b","component":{"kind":"image","grid":2,"pixels":[1,0,0,1],"radius":[0,2]},"seconds":1,"checks":[{"at":0,"metric":"rms","value":0.5,"tolerance":0.00001}]}]})
}

fn local(root: &Path) -> Client {
    Client::new(&["--output-dir", root.to_str().unwrap()])
}
fn data(v: &Value) -> &Value {
    &v["structuredContent"]
}
fn images(v: &Value) -> usize {
    v["content"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|b| b["type"] == "image")
        .count()
}

#[test]
fn shots_mix_exact_frames_and_display_times() {
    let out = tempfile::tempdir().unwrap();
    let mut c = local(out.path());
    let draft = c.call(
        "draft",
        json!({
            "project":{"fps":30,"width":320,"chapters":[
                {"id":"a","component":{"kind":"rotation"},"seconds":60}
            ]},
            "shots":[{"chapter":"a","at":[{"frame":1529},51.033333333,{"frame":1531}]}]
        }),
    );
    let v = data(&draft);
    let tiles = v["tiles"].as_array().unwrap_or_else(|| panic!("{v}"));
    let frames: Vec<_> = tiles.iter().map(|t| t["frame"].as_u64().unwrap()).collect();
    assert_eq!(frames, [1529, 1530, 1531]);
    let invalid = c.call(
        "inspect",
        json!({"job_id":v["job_id"],
        "shots":[{"chapter":"a","at":[{"frame":1800}]}]}),
    );
    assert_eq!(invalid["isError"], true);
}

#[test]
fn four_tools_and_one_read_only_preview() {
    let out = tempfile::tempdir().unwrap();
    let mut c = local(out.path());
    let list = c.request("tools/list", json!({}));
    let mut names = list["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .collect::<Vec<_>>();
    names.sort_unstable();
    assert_eq!(names, ["draft", "edit", "finish", "inspect"]);
    let api = c.call("inspect", json!({"api":"text,layers"}));
    assert!(data(&api)["text"].as_str().unwrap().contains("with_number"));
    assert!(
        data(&api)["layers"]
            .as_str()
            .unwrap()
            .contains("PointBatch")
            || data(&api)["layers"].as_str().unwrap().contains("points(")
    );
    let request = json!({"project":production_project()});
    let draft = c.call("draft", request.clone());
    let v = data(&draft);
    assert_eq!(v["status"], "done", "{v}");
    assert_eq!(images(&draft), 1);
    let dir = out.path().join(v["job_id"].as_str().unwrap());
    assert!(!dir.join("movie.mp4").exists());
    let entries = || fs::read_dir(&dir).unwrap().count();
    let before = entries();
    let view = c.call(
        "inspect",
        json!({"job_id":v["job_id"],"chapter":"a","at":[0.1,0.5,0.9],"crop":[0,0,80,64]}),
    );
    assert_eq!(data(&view)["frames"], json!([1, 5, 9]));
    assert_eq!(images(&view), 1);
    let sheet = c.call(
        "inspect",
        json!({"job_id":v["job_id"],"shots":[
            {"chapter":"b","at":[0.2]},
            {"chapter":"a","at":[0.5,0.51],"crop":[0,0,64,64]},
            {"chapter":"a","at":[0.5],"crop":[64,0,64,64]}
        ]}),
    );
    assert_eq!(images(&sheet), 1);
    assert_eq!(data(&sheet)["source"], "scene");
    let tiles = data(&sheet)["tiles"].as_array().unwrap();
    assert_eq!(tiles.len(), 3);
    assert_eq!(tiles[0]["chapter"], "b");
    assert_eq!(tiles[1]["frame"], 5);
    assert_eq!(tiles[2]["rect"], json!([384, 0, 64, 64]));
    let invalid = c.call(
        "inspect",
        json!({"job_id":v["job_id"],"shots":[{"chapter":"a","crop":[0,0,321,1]}]}),
    );
    assert_eq!(invalid["isError"], true);
    assert_eq!(before, entries());
    let bad = c.call(
        "inspect",
        json!({"job_id":v["job_id"],"chapter":"a","at":[0,0.1,0.2,0.3]}),
    );
    assert_eq!(bad["isError"], true);
    drop(c);
    let mut c = local(out.path());
    let same = c.call("draft", request);
    assert_eq!(data(&same)["job_id"], v["job_id"]);
    assert_eq!(data(&same)["reused_draft"], true);
    assert_eq!(images(&same), 0);
    fs::write(dir.join("proof-0.png"), b"changed").unwrap();
    let broken = c.call("finish", json!({"job_id":v["job_id"]}));
    assert_eq!(broken["isError"], true);
}

#[test]
fn choose_shots_in_draft_and_edit_without_losing_revisions() {
    let out = tempfile::tempdir().unwrap();
    let mut c = local(out.path());
    let shots = json!([{"chapter":"a","at":[0.5],"metrics":["re"]},{"chapter":"a","at":[0.5],"crop":[0,0,32,32],"metrics":["im","bad"]}]);
    let req = json!({"project":production_project(),"shots":shots});
    let draft = c.call("draft", req.clone());
    let v = data(&draft);
    assert_eq!(v["status"], "done", "{v}");
    assert_eq!(images(&draft), 1);
    assert_eq!(v["tiles"][0]["metrics"], json!({"re":-1.0}));
    assert_eq!(v["tiles"][1]["available"], json!(["im", "re"]));
    assert!(v["tiles"][1]["metrics"]["im"].is_number());
    let same = c.call("draft", req);
    assert_eq!(data(&same)["reused_draft"], true);
    assert_eq!(images(&same), 1);
    let changed = c.call(
        "edit",
        json!({"job_id":v["job_id"],"changes":{"a":{"caption":"Updated"}},"shots":shots}),
    );
    assert_eq!(data(&changed)["tiles"][0]["frame"], 5, "{}", data(&changed));
    let typo=c.call("edit",json!({"job_id":data(&changed)["job_id"],"changes":{"a":{"caption":"New"}},"shots":[{"chapter":"wrong","at":[0]}]}));
    let e = data(&typo);
    assert_eq!(e["status"], "done", "{e}");
    assert!(e["preview_error"].is_string());
    assert_ne!(e["job_id"], data(&changed)["job_id"]);
    let view = c.call(
        "inspect",
        json!({"job_id":e["job_id"],"shots":shots,"api":"text"}),
    );
    assert!(data(&view)["api"]["text"].is_string());
    assert_eq!(data(&view)["tiles"][0]["frame"], 5);
}

#[test]
fn rooted_inputs_and_stable_snapshot_guards() {
    let out = tempfile::tempdir().unwrap();
    let input = tempfile::tempdir().unwrap();
    let mut c = Client::new(&[
        "--root",
        input.path().to_str().unwrap(),
        "--output-dir",
        out.path().to_str().unwrap(),
    ]);
    let mut project = production_project();
    let file = input.path().join("demo.noema.json");
    fs::write(&file, project.to_string()).unwrap();
    let first = c.call("draft", json!({"project":"demo.noema.json"}));
    let id = &data(&first)["job_id"];
    assert!(id.is_string());
    fs::remove_file(file).unwrap();
    let revised = c.call(
        "edit",
        json!({"job_id":id,"changes":{"b":{"caption":"Update"}}}),
    );
    assert_eq!(data(&revised)["reused"], 1);
    project["chapters"].as_array_mut().unwrap().reverse();
    let reordered = c.call("draft", json!({"base_id":id,"project":project}));
    assert_eq!(data(&reordered)["reused"], 2);
    assert_eq!(data(&reordered)["new_cuts"][0], json!(["b", "a"]));
    project["chapters"][1]["checks"][0]["value"] = json!(4.);
    let bad = c.call("draft", json!({"base_id":id,"project":project}));
    assert_eq!(bad["isError"], true);
    let other = out.path().join("outside.noema.json");
    fs::write(&other, production_project().to_string()).unwrap();
    assert_eq!(c.call("draft", json!({"project":other}))["isError"], true);
    assert_eq!(
        c.call("draft", json!({"project":{"kind":"rotation","video":true}}))["isError"],
        true
    );
}

#[test]
fn film_and_mcp_share_one_file_history_and_reject_stale_views() {
    let out = tempfile::tempdir().unwrap();
    let input = tempfile::tempdir().unwrap();
    let mut c = Client::new(&[
        "--root",
        input.path().to_str().unwrap(),
        "--output-dir",
        out.path().to_str().unwrap(),
    ]);
    let mut project = production_project();
    let file = input.path().join("demo.noema.json");
    let film = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_noema"))
            .arg("film")
            .arg(&file)
            .args(args)
            .arg("--jobs")
            .arg(out.path())
            .output()
            .unwrap()
    };
    let request = json!({"project":"demo.noema.json"});
    fs::write(&file, project.to_string()).unwrap();
    let first = c.call("draft", request.clone());
    let seen = film(&["preview", "--chapter", "a"]);
    assert!(seen.status.success(), "{:?}", seen.stderr);
    let preview: Value = serde_json::from_slice(&seen.stdout).unwrap();
    assert_eq!(preview["job_id"], data(&first)["job_id"]);
    project["chapters"][0]["caption"] = json!("Updated");
    fs::write(&file, project.to_string()).unwrap();
    assert!(!film(&["preview"]).status.success());
    let next = c.call("draft", request.clone());
    assert_eq!(data(&next)["reused"], 1);
    let again = film(&["draft"]);
    assert!(again.status.success());
    let same: Value = serde_json::from_slice(&again.stdout).unwrap();
    assert_eq!(same["job_id"], data(&next)["job_id"]);
    assert_eq!(same["reused_draft"], true);
    assert!(same.get("image").is_none());
    project["chapters"][1]["checks"][0]["value"] = json!(0.);
    fs::write(&file, project.to_string()).unwrap();
    assert_eq!(c.call("draft", request)["isError"], true);
}

#[test]
fn pending_corrections_can_remove_the_last_bad_change_and_keep_parameters() {
    let out = tempfile::tempdir().unwrap();
    let mut c = local(out.path());
    let initial = c.call(
        "draft",
        json!({"project":{"width":320,"parameters":{"n":1},
        "style":{"seconds":2},"templates":{"turn":{"kind":"rotation","turns":"$n"}},
        "chapters":[{"id":"a","use":"turn"},{"id":"b","kind":"rotation"}]}}),
    );
    let id = &data(&initial)["job_id"];
    let failed = c.call(
        "edit",
        json!({"job_id":id,"changes":{"wrong":{"focus":[1]}},"parameters":{"n":2},"shots":[{"chapter":"a","at":[0],"metrics":["re"]}]}),
    );
    let token = &data(&failed)["metrics"]["pending_id"];
    assert!(token.is_string());
    let fixed = c.call(
        "edit",
        json!({"job_id":id,"pending_id":token,"changes":{"wrong":null}}),
    );
    assert_eq!(data(&fixed)["status"], "done");
    assert_eq!(data(&fixed)["reused"], 1);
    assert_eq!(data(&fixed)["tiles"][0]["metrics"]["re"], 1.0);
}

#[test]
fn delta_retry_keeps_valid_edits_and_commits_once() {
    let dir = tempfile::tempdir().unwrap();
    let mut c = local(dir.path());
    let initial = c.call(
        "draft",
        json!({"project":{"fps":10,"chapters":[
        {"id":"a","kind":"rotation"},
        {"id":"b","kind":"rotation","turns":2,"seconds":2,"checks":[[{"frame":10},"re",-1,1e-6]]},
        {"id":"c","kind":"rotation"}]}}),
    );
    let failed = data(&initial);
    assert_eq!(failed["status"], "failed");
    let rejected = c.call(
        "edit",
        json!({"job_id":failed["job_id"],"changes":{"b":{"turns":1},"wrong":{"focus":[1]}}}),
    );
    let token = &data(&rejected)["metrics"]["pending_id"];
    assert!(token.is_string());
    let request = json!({"job_id":failed["job_id"],"pending_id":token,"changes":{"wrong":null}});
    let reply = c.call("edit", request.clone());
    let fixed = data(&reply);
    assert_eq!(fixed["status"], "done", "{fixed}");
    assert_eq!(fixed["reused"], 2);
    let retry = c.call("edit", request);
    assert_eq!(data(&retry)["job_id"], fixed["job_id"]);
    assert_eq!(images(&retry), 0);
    let focus = c.call(
        "edit",
        json!({"job_id":fixed["job_id"],"changes":{"b":{"focus":[0.5]}}}),
    );
    assert_eq!(data(&focus)["tiles"].as_array().unwrap().len(), 1);
}

#[test]
fn export_needs_no_page_ack_and_rechecks_reused_bytes() {
    if Command::new("ffmpeg").arg("-version").output().is_err() {
        return;
    }
    let out = tempfile::tempdir().unwrap();
    let mut c = local(out.path());
    let mut project = production_project();
    for i in 0..3 {
        let mut chapter = project["chapters"][0].clone();
        chapter["id"] = json!(format!("tail{i}"));
        project["chapters"].as_array_mut().unwrap().push(chapter);
    }
    let draft = c.call("draft", json!({"project":project}));
    let id = &data(&draft)["job_id"];
    assert!(data(&draft)["next_offset"].is_number());
    let published = c.call("finish", json!({"job_id":id,"wait_seconds":60}));
    let s = data(&published);
    assert_eq!(s["status"], "done", "{s}");
    assert_eq!(s["decoded_frames"], 50);
    assert_eq!(s["next"], "deliver", "{s}");
    assert_eq!(images(&published), 0);
    assert!(s.get("adaptive").is_none());
    assert!(s.get("timing_file").is_none());
    let exact = c.call(
        "inspect",
        json!({"job_id":s["job_id"],"shots":[
            {"chapter":"b","at":[0.2],"crop":[0,0,16,12]},
            {"chapter":"a","at":[0.1],"crop":[20,20,12,10]}
        ]}),
    );
    assert_eq!(data(&exact)["source"], "decoded_movie");
    assert_eq!(data(&exact)["tiles"][0]["movie_frame"], 12);
    assert_eq!(data(&exact)["tiles"][1]["movie_frame"], 1);
    assert_eq!(images(&exact), 1);
    let waited = c.call("inspect", json!({"job_id":s["job_id"],"wait_seconds":1}));
    assert_eq!(data(&waited)["draft_id"], *id);
    assert_eq!(data(&waited)["next"], "deliver");
    assert_eq!(images(&waited), images(&published));
    let movie = Path::new(s["video"].as_str().unwrap());
    let dir = movie.parent().unwrap();
    assert_eq!(
        fs::read_dir(dir)
            .unwrap()
            .flatten()
            .filter(|f| f.path().extension().is_some_and(|ext| ext == "mp4"))
            .count(),
        1
    );
    let metadata = Command::new("ffmpeg")
        .args(["-v", "error", "-i"])
        .arg(movie)
        .args(["-f", "ffmetadata", "-"])
        .output()
        .unwrap();
    assert!(metadata.status.success());
    assert_eq!(
        String::from_utf8_lossy(&metadata.stdout)
            .matches("[CHAPTER]")
            .count(),
        5
    );
    let again = c.call("finish", json!({"job_id":id}));
    assert_eq!(data(&again)["reused_master"], true);
    assert_eq!(data(&again)["next"], "deliver");
    let revised = c.call("edit", json!({"job_id":id,"changes":{"a":{"focus":[0.2]}}}));
    let second = c.call("finish", json!({"job_id":data(&revised)["job_id"]}));
    assert_eq!(data(&second)["reused_encode"], true);
    assert_eq!(data(&second)["decoded_frames"], 50);
    let different = c.call(
        "edit",
        json!({"job_id":id,"changes":{"a":{"caption":"New caption"}}}),
    );
    let third = c.call("finish", json!({"job_id":data(&different)["job_id"]}));
    assert_eq!(data(&third)["status"], "done");
    assert_ne!(data(&third)["reused_encode"], true);
}

#[test]
fn drafts_report_independent_failures_and_resume_dependencies() {
    let dir = tempfile::tempdir().unwrap();
    let mut client = Client::new(&["--output-dir", dir.path().to_str().unwrap()]);
    let request = json!({"project":{"width":480,"fps":10,
        "parameters":{"turns":2},"templates":{"spin":{"kind":"rotation","turns":"$turns","seconds":4,
           "checks":[[2,"re",-1,1e-6]],"invariants":[["re^2+im^2",1,1e-6]]}},
        "chapters":[
            {"id":"a","use":"spin"},{"id":"wait","use":"spin","depends_on":["a"]},
            {"id":"good","use":"spin","turns":1},{"id":"b","use":"spin","focus":[1.2]}
        ]
    }});
    let reply = client.call("draft", request);
    let draft = &reply["structuredContent"];
    assert_eq!(draft["failure_count"], 2, "{draft}");
    assert_eq!(draft["blocked_count"], 1);
    assert_eq!(draft["risk_tiles"].as_array().unwrap().len(), 2);
    let fixed = client.call(
        "edit",
        json!({"job_id":draft["job_id"],"parameters":{"turns":1}}),
    );
    let ok = &fixed["structuredContent"];
    assert_eq!(ok["status"], "done", "{ok}");
    assert_eq!(ok["reused"], 1);
    assert_eq!(ok["focus"][0]["reason"], "author");
    assert_eq!(ok["focus"][0]["frame"], 12);
    assert!(ok.get("video").is_none());
}

#[test]
fn draft_explains_multiple_same_chapter_failures_on_the_export_clock() {
    let dir = tempfile::tempdir().unwrap();
    let mut c = Client::new(&["--output-dir", dir.path().to_str().unwrap()]);
    let reply = c.call(
        "draft",
        json!({"project":{"fps":10,"kind":"rotation","seconds":1,
            "checks":[[0,"re",1,1e-6],[0.05,"re",-1,1e-6],[0.3,"wrong",0,1e-6]],
            "invariants":[["re^2+im^2",2,1e-6]]
        }}),
    );
    let issue = &reply["structuredContent"]["issue"];
    assert_eq!(issue["field"], "checks[1]", "{reply}");
    assert_eq!(issue["conflicts_with"], "checks[0]");
    assert_eq!(issue["time"], 0.);
    assert_eq!(issue["at"], 0.05);
    assert_eq!(issue["also"][0]["available"], json!(["im", "re"]));
    assert_eq!(issue["also"][1]["field"], "invariants[0]");
    assert_eq!(issue["failed_samples"], 7);
    assert_eq!(issue["also"].as_array().unwrap().len(), 2);
}

#[test]
fn preflight_is_advisory_and_budget_change_reuses_visual_checks() {
    let dir = tempfile::tempdir().unwrap();
    let mut c = Client::new(&["--output-dir", dir.path().to_str().unwrap()]);
    let draft = c.call(
        "draft",
        json!({"project":{"kind":"rotation","turns":6,"seconds":2,
        "auto_repair":false,"width":1920,"render_budget_mib":1,"accent":[12,16,31],"fps":4,"focus":[0.5,1.25]}}),
    );
    let d = &draft["structuredContent"];
    assert_eq!(d["status"], "done", "{d}");
    let notes = d["preflight"].as_array().unwrap();
    for code in [
        "stream_budget",
        "unshown_focus",
        "motion_alias",
        "low_contrast",
    ] {
        assert!(notes.iter().any(|n| n["code"] == code), "{d}");
    }
    let before = std::fs::read_dir(dir.path()).unwrap().count();
    let invalid = c.call(
        "edit",
        json!({"job_id":d["job_id"],"changes":{
            "lesson":{"checks":[]},"missing":{"caption":"ignored"}
        }}),
    );
    assert_eq!(invalid["structuredContent"]["metrics"]["input_count"], 2);
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), before);
    let revised = c.call("edit", json!({"job_id":d["job_id"],"render_budget_mib":32}));
    let r = &revised["structuredContent"];
    assert_eq!(r["reused"], 1, "{r}");
    assert!(r["preflight"]
        .as_array()
        .unwrap()
        .iter()
        .all(|n| n["code"] != "stream_budget"));
}

#[test]
fn draft_supplies_missing_focus_without_an_inspect_call() {
    let dir = tempfile::tempdir().unwrap();
    let mut c = local(dir.path());
    let r = c.call(
        "draft",
        json!({"project":{"kind":"rotation","width":640,"seconds":3,"fps":10,
        "focus":[0.1,0.3,0.5,0.7,0.9,1.1]}}),
    );
    let d = data(&r);
    assert_eq!(images(&r), 1);
    let n = d["preflight"]
        .as_array()
        .unwrap()
        .iter()
        .find(|n| n["code"] == "unshown_focus")
        .unwrap();
    assert_eq!(n["included_at_y"], 450, "{d}");
    let more = d["supplement"].as_array().unwrap();
    assert_eq!(more.len(), 2);
    assert!(more.iter().all(|m| m["rect"][2] == 400));
    let mut frames = Vec::new();
    for field in ["frames", "focus_frames"] {
        frames.extend(
            d["tiles"][0][field]
                .as_array()
                .unwrap()
                .iter()
                .filter_map(Value::as_u64),
        );
    }
    frames.extend(more.iter().filter_map(|m| m["frame"].as_u64()));
    assert!([1, 3, 5, 7, 9, 11].iter().all(|k| frames.contains(k)));
}

#[test]
fn repairs_keep_evidence_and_add_one_row_in_the_same_preview() {
    let dir = tempfile::tempdir().unwrap();
    let mut c = Client::new(&["--output-dir", dir.path().to_str().unwrap()]);
    let reply = c.call(
        "draft",
        json!({"project":{
            "fps":10,"accent":[12,16,31],"chapters":[
              {"id":"one","kind":"rotation","seconds":2,"caption":"A line\nAnother line",
              "focus":[0.2,0.21,1,1.7,2],"checks":[[0," Real ",1,1e-6],[1,"im",0,1e-6]]},
              {"id":"two","kind":"rotation","seconds":2},
              {"id":"three","kind":"rotation","seconds":2}
            ]
        }}),
    );
    let info = &reply["structuredContent"];
    assert_eq!(info["status"], "done", "{info}");
    assert!(info["preflight"].is_null(), "{info}");
    assert_eq!(
        info["tiles"][0],
        json!({"chapter":"one","frames":[0,10,19],"focus_frames":[2,17]})
    );
    assert_eq!(info["next_offset"], 2);
    let path = dir.path().join(info["job_id"].as_str().unwrap());
    let report: Value =
        serde_json::from_slice(&fs::read(path.join("report-0.json")).unwrap()).unwrap();
    assert_eq!(report["checks"][0]["check"]["metric"], " Real ");
    assert_eq!(report["checks"][0]["resolved_metric"], "re");
    assert_eq!(report["repair"]["text_fit"]["caption"]["lines"], 2);
    assert_eq!(report["repair"]["focus_end"], 19);
    assert!(report["repair"]["text_contrast"].is_object());
    let picture = c.call(
        "inspect",
        json!({"job_id":info["job_id"],"chapter":"one","at":[0.2]}),
    );
    assert_eq!(picture["structuredContent"]["frames"], json!([2]));
    let next = c.call(
        "inspect",
        json!({"job_id":info["job_id"],"offset":info["next_offset"]}),
    );
    assert_eq!(next["structuredContent"]["tiles"][0]["chapter"], "three");
    let update = c.call(
        "edit",
        json!({"job_id":info["job_id"],"changes":{"three":{"turns":2}}}),
    );
    assert_eq!(update["structuredContent"]["reused"], 2);
    let bad = c.call(
        "draft",
        json!({"project":{"kind":"rotation","seconds":2,
        "checks":[[0,"real",1,0],[0,"re",-1,0]]}}),
    );
    assert_eq!(
        bad["structuredContent"]["issue"]["conflicts_with"],
        "checks[0]"
    );
}
