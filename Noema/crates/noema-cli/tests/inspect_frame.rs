use serde_json::Value;
use std::{
    fs,
    path::Path,
    process::{Command, Output},
};

fn run(path: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_noema"))
        .arg("inspect-frame")
        .arg(path)
        .args(args)
        .output()
        .unwrap()
}
fn row(path: &Path, args: &[&str]) -> Value {
    let out = run(path, args);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).unwrap()
}

const SOURCE: &str = r#"dsl_version="0.2" scene "Probe" {
  world {
    param x:f64=0
    fn f(z)=0.5*z + 1
    axes axis=axes_2d(x:[-2,2],y:[-3,3],step:1,labels:true)
    curve graph=plot(f,range:[-2,2],breaks:[0])
  }
  beat show (template:top_formula_bottom_visual) {
    slot.banner: @x
    slot.canvas: [axis,graph]
    cue sweep_x (duration: range(2s,2s,pref:2s)) {sweep(@x,to:2)}
  }
  beat hide_plot {slot.banner:@x cue settle (duration:range(1s,1s,pref:1s)) {} }
}"#;

#[test]
fn exact_frames_preserve_ticks_branches_format_and_visibility() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("scene.noema");
    fs::write(&path, SOURCE).unwrap();
    let result = row(
        &path,
        &["--frame", "60", "--select", "x,axis,graph,missing"],
    );
    assert_eq!(result["version"], 1);
    assert_eq!(result["time"], 1.);
    assert_eq!(result["beat"], "show");
    assert_eq!(result["cues"][0], "sweep_x");
    let readings = &result["readings"];
    assert_eq!(readings["x"]["value"], 1.);
    assert_eq!(readings["x"]["unit"], "unspecified");
    assert_eq!(readings["x"]["displays"][0]["text"], "1.00");
    assert_eq!(readings["x"]["displays"][0]["view"], "banner");
    let ticks = readings["axis"]["views"][0]["ticks"].as_array().unwrap();
    assert!(ticks
        .iter()
        .any(|k| k["axis"] == "x" && k["value"] == 0. && k["text"] == "0"));
    let draws = noema_ir::eval(
        &noema_solver::solve(&noema_dsl::parse(SOURCE).unwrap(), &Default::default()).unwrap(),
        1.,
    )
    .draws;
    assert_eq!(
        ticks.len(),
        draws
            .iter()
            .filter(|d| d.semantic == "axis_tick_label")
            .count()
    );
    let segments = readings["graph"]["views"][0]["segments"]
        .as_array()
        .unwrap();
    assert!(segments.len() >= 2);
    assert!(segments.iter().all(|s| {
        let p = s.as_array().unwrap();
        p.first().unwrap()[0].as_f64().unwrap().signum()
            == p.last().unwrap()[0].as_f64().unwrap().signum()
    }));
    assert_eq!(readings["missing"]["status"], "unknown_entity");
    let hidden = row(&path, &["--time", "2.9", "--select", "graph"]);
    assert_eq!(hidden["readings"]["graph"]["views"][0]["visible"], false);
    let end = row(&path, &["--time", "3", "--select", "x"]);
    assert!(end["frame"].is_null());
    assert_eq!(end["terminal"], true);
    assert!(!run(&path, &["--frame", "180", "--select", "x"])
        .status
        .success());
    let off_grid = row(&path, &["--time", "0.1234", "--select", "x"]);
    assert!(off_grid["frame"].is_null());
    let half = row(&path, &["--fps", "30", "--frame", "30", "--select", "x"]);
    assert_eq!(half["readings"]["x"], readings["x"]);
}

#[test]
fn pointer_range_uses_integer_indices_and_exact_text() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../skills/noema-pedagogy/examples/discrete-structures.noema");
    let out = run(
        &path,
        &[
            "--fps",
            "24",
            "--range",
            "25..27",
            "--select",
            "selected,idx",
        ],
    );
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let lines: Vec<Value> = serde_json::Deserializer::from_slice(&out.stdout)
        .into_iter()
        .map(|r| r.unwrap())
        .collect();
    assert_eq!(lines.len(), 3);
    assert_eq!(lines[0]["type"], "header");
    assert_eq!(lines[0]["fps"], 24);
    for (i, r) in lines[1..].iter().enumerate() {
        assert_eq!(r["frame"], 25 + i);
        let index = r["readings"]["idx"]["value"].as_f64().unwrap().round() as usize;
        assert_eq!(r["readings"]["selected"]["index"], index);
        assert_eq!(
            r["readings"]["selected"]["displays"][0]["text"],
            index.to_string()
        );
    }
}

#[test]
fn panel_samples_use_the_evaluated_view_origin_and_duplicate_geometry_is_referenced() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("scene.noema");
    fs::write(&path, SOURCE).unwrap();
    let r = row(
        &path,
        &[
            "--time", "1", "--view", "canvas", "--space", "panel", "--select", "graph",
        ],
    );
    let v = &r["readings"]["graph"]["views"][0];
    assert_eq!(
        v["coordinates"],
        serde_json::json!({"space":"panel","unit":"vu","origin":"panel_top_left","y_direction":"down"})
    );
    let ir = noema_solver::solve(&noema_dsl::parse(SOURCE).unwrap(), &Default::default()).unwrap();
    let draws = noema_ir::eval(&ir, 1.).draws;
    let origin = draws
        .iter()
        .find_map(|d| match d.shape {
            noema_ir::Shape::Rect { rect, .. } if d.id.instance_path == "panel:canvas" => {
                Some([rect[0], rect[1]])
            }
            _ => None,
        })
        .unwrap();
    let actual: Vec<_> = draws
        .iter()
        .filter_map(|d| match &d.shape {
            noema_ir::Shape::Polyline { points, .. }
                if d.semantic == "curve" && d.id.math_id == "graph" =>
            {
                Some(
                    points
                        .iter()
                        .map(|p| [p[0] - origin[0], p[1] - origin[1]])
                        .collect::<Vec<_>>(),
                )
            }
            _ => None,
        })
        .collect();
    let queried: Vec<Vec<[f64; 2]>> = serde_json::from_value(v["segments"].clone()).unwrap();
    assert_eq!(queried, actual);
    let out = run(&path, &["--range", "20..23", "--select", "graph"]);
    assert!(out.status.success());
    let rows: Vec<Value> = serde_json::Deserializer::from_slice(&out.stdout)
        .into_iter()
        .map(|v| v.unwrap())
        .collect();
    assert_eq!(rows.iter().filter(|r| r["type"] == "data").count(), 1);
    assert_eq!(rows[1]["entity"], "graph");
    assert!(rows[1]["views"][0]["segments"].is_array());
    for r in &rows[2..] {
        assert_eq!(r["readings"]["graph"]["data_ref"], rows[1]["revision"]);
    }
}

#[test]
fn resolved_input_requires_current_measurement_metadata() {
    let ir = noema_solver::solve(&noema_dsl::parse(SOURCE).unwrap(), &Default::default()).unwrap();
    let mut raw = serde_json::to_value(&ir).unwrap();
    raw.as_object_mut().unwrap().remove("frame_semantics");
    assert!(serde_json::from_value::<noema_ir::ResolvedScene>(raw).is_err());
}

#[test]
fn selected_callout_exposes_the_projected_leader_and_text_in_its_view() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("callout.noema");
    fs::write(
        &path,
        r#"dsl_version="0.2" scene "Annotation" {
        world {vec v=[1,1]}
        beat show {
            slot.canvas:[v]
            cue label (duration:range(2s,2s,pref:2s)) {callout(@v,text:"tip",side:right)}
        }
    }"#,
    )
    .unwrap();
    let r = row(
        &path,
        &["--time", "1.99", "--select", "v", "--space", "panel"],
    );
    let annotation = &r["readings"]["v"]["callouts"][0];
    assert_eq!(annotation["text"], "tip");
    assert_eq!(annotation["view"], "canvas");
    assert_eq!(annotation["coordinates"]["unit"], "vu");
    assert_eq!(
        annotation["leader"][0]["points"].as_array().unwrap().len(),
        3
    );
    assert_eq!(
        annotation["lines"][0]["bounds"].as_array().unwrap().len(),
        4
    );
}

#[test]
fn native_preview_writes_png_and_rejects_removed_web_routes() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("source.noema");
    fs::write(&input, SOURCE).unwrap();
    let preview = |file: &str| {
        Command::new(env!("CARGO_BIN_EXE_noema"))
            .arg("preview")
            .arg(&input)
            .arg("-o")
            .arg(dir.path().join(file))
            .output()
            .unwrap()
            .status
            .success()
    };
    assert!(preview("still.png"));
    assert!(fs::read(dir.path().join("still.png"))
        .unwrap()
        .starts_with(b"\x89PNG"));
    assert!(!preview("old.html"));
    assert!(!dir.path().join("old.html").exists());
    assert!(!Command::new(env!("CARGO_BIN_EXE_noema"))
        .args(["serve", "--help"])
        .output()
        .unwrap()
        .status
        .success());
}

#[test]
fn one_explicit_local_sheet_preserves_every_requested_frame_and_metric() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("scene.noema.json");
    fs::write(
        &path,
        r#"{"width":320,"fps":16,"id":"spin","kind":"rotation","seconds":3}"#,
    )
    .unwrap();
    let times = (0..48).map(|k| k as f64 / 16.).collect::<Vec<_>>();
    let shots = serde_json::json!([{"chapter":"spin","at":times,"metrics":["re"]}]).to_string();
    let out = Command::new(env!("CARGO_BIN_EXE_noema"))
        .current_dir(dir.path())
        .arg("film")
        .arg(&path)
        .args(["draft", "--shots", &shots, "-o", "sheet.png"])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let result: Value = serde_json::from_slice(&out.stdout).unwrap();
    let tiles = result["tiles"]
        .as_array()
        .expect("expected one complete sheet");
    let png = tiny_skia::Pixmap::load_png(dir.path().join("sheet.png")).unwrap();
    assert_eq!(tiles.len(), 48);
    for (i, t) in tiles.iter().enumerate() {
        assert_eq!(t["frame"], i);
        assert!(t["metrics"]["re"].is_number());
        let [x, y, w, h]: [u32; 4] = serde_json::from_value(t["rect"].clone()).unwrap();
        assert!(x + w <= png.width() && y + h <= png.height());
    }
    let out = Command::new(env!("CARGO_BIN_EXE_noema"))
        .arg("film")
        .arg(&path)
        .args(["preview", "--shots", &shots])
        .output()
        .unwrap();
    assert!(!out.status.success());
}
