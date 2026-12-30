use ab_core::{Catalog, Recipe};
use serde_json::{Value, json};
use std::fs;
fn cases() -> Value {
    serde_json::from_str(include_str!("cases.json")).unwrap()
}
#[test]
fn shared_imports() {
    let data = cases();
    let dir = std::env::temp_dir().join(format!("v2-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    for (name, raw) in data["sources"].as_object().unwrap() {
        fs::write(dir.join(format!("{name}.abr")), raw.as_str().unwrap()).unwrap();
    }
    let c = Catalog::scan(&dir).unwrap();
    assert!(c.skipped.is_empty(), "{:?}", c.skipped);
    assert_eq!(
        c.bridge_plan().unwrap()["org.ab.vim"][0]["version"],
        "1.0.2"
    );
    let node = c.template("compressor", "compress", true).unwrap();
    let plain = data["sources"]["compressor"]
        .as_str()
        .unwrap()
        .split("\nui:")
        .next()
        .unwrap()
        .to_owned()
        + "\nbindings: []\n---\n输出保存在源视频旁。已有文件不会被覆盖。\n";
    let plain = Recipe::parse(&plain).unwrap();
    assert_eq!(
        plain.form().unwrap()[0]["fields"].as_array().unwrap().len(),
        2
    );
    assert_eq!(plain.action("compress").unwrap(), &node["spec"]);
    let app = c.apps.iter().find(|a| a.id == "compressor").unwrap();
    let handle = json!({"resource":"video","handle":"r1"});
    let args = json!({"source":handle});
    assert_eq!(app.form().unwrap()[0]["fields"][0]["parameter"], "source");
    assert_eq!(
        ab_core::capability::step_args(&node, 0, &args, &json!({}), &[]).unwrap()["quality"],
        "standard"
    );
    assert!(!app.context(&json!({})).to_string().contains("segmented"));
    for preset in ["high", "standard", "compact"] {
        let supplied = json!({"source":handle,"quality":preset});
        assert_eq!(
            ab_core::capability::step_args(&node, 0, &supplied, &json!({}), &[]).unwrap(),
            supplied
        );
    }
    let seq = c.template("archive", "start", false).unwrap();
    assert_eq!(
        seq["spec"]["run"]["steps"][1]["args"]["original"],
        json!({"step":0,"field":"output"})
    );
    assert_eq!(
        seq["spec"]["returns"]["compressed"]["from"],
        json!(["encode", "output"])
    );
    let project =
        |results: &[Value]| ab_core::capability::step_args(&seq, 1, &args, &json!({}), results);
    assert!(project(&[]).is_err());
    assert!(project(&[json!({"output":{"resource":"file","handle":"r2"}})]).is_err());
    assert_eq!(
        project(&[json!({"output":handle})]).unwrap(),
        json!({"original":{"resource":"file","handle":"r1"},"variant":"backup"})
    );
    for edit in data["invalid"].as_array().unwrap() {
        let name = edit[0].as_str().unwrap();
        let old = data["sources"][name].as_str().unwrap();
        let file = dir.join(format!("{name}.abr"));
        fs::write(
            &file,
            old.replacen(edit[1].as_str().unwrap(), edit[2].as_str().unwrap(), 1),
        )
        .unwrap();
        assert!(!Catalog::scan(&dir).unwrap().skipped.is_empty(), "{edit}");
        fs::write(&file, old).unwrap();
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn inputs_and_visibility() {
    let d = Recipe::parse(cases()["sources"]["audio"].as_str().unwrap()).unwrap();
    let state = json!({"connected":true,"volume":0});
    let ctx = d.context(&state);
    assert_eq!(ctx["state"], json!({"volume":0}));
    assert_eq!(d.context(&json!({"connected":1}))["actions"], json!({}));
    for k in ["provider", "executor", "when", "connected", "bindings"] {
        assert!(!ctx.to_string().contains(k));
    }
    for args in [
        json!({}),
        json!({"volume":-1}),
        json!({"volume":101}),
        json!({"volume":true}),
        json!({"volume":"1"}),
        json!({"volume":1,"extra":1}),
    ] {
        assert!(d.prepare("set_volume", &args, &state, true).is_err());
    }
    assert_eq!(
        d.prepare("set_volume", &json!({"volume":0}), &state, true)
            .unwrap(),
        json!({"volume":0})
    );
}

#[test]
fn sequence_results_and_cycles() {
    let data = cases();
    let ff = Recipe::parse(data["sources"]["ffmpeg"].as_str().unwrap()).unwrap();
    let raw = data["old"].as_str().unwrap();
    let steps = raw.replacen(
        "  standard:",
        r#"        - target: ffmpeg
          revision: 2
          action: compress
          args: {source: {step: 0, field: output}, quality: compact}
  standard:"#,
        1,
    );
    let app = Recipe::parse(&steps).unwrap();
    let mut c = Catalog {
        apps: vec![app],
        descriptions: vec![ff],
        ..Default::default()
    };
    let plan = c.template("compressor", "high", false).unwrap();
    let args = json!({"source":{"resource":"video","handle":"tmp_1"}});
    let out = json!({"output":{"resource":"video","handle":"tmp_2"}});
    assert!(ab_core::capability::step_args(&plan, 1, &args, &json!({}), &[]).is_err());
    assert_eq!(
        ab_core::capability::step_args(&plan, 1, &args, &json!({}), &[out]).unwrap()["source"]["handle"],
        "tmp_2"
    );
    for (id, target) in [
        ("first", "second"),
        ("second", "first"),
        ("direct", "direct"),
    ] {
        let def = format!(
            "---\nversion: 2\nid: {id}\nrevision: 1\nkind: service\nbindings: []\nactions:\n  loop:\n    label: 循环\n    composable: true\n    run:\n      type: sequence\n      steps:\n        - {{target: {target}, revision: 1, action: loop, args: {{}}}}\n---\n"
        );
        c.descriptions.push(Recipe::parse(&def).unwrap());
    }
    for id in ["first", "direct"] {
        assert!(c.template(id, "loop", false).unwrap_err().contains("循环"));
    }
}
