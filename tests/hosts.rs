//! 只模拟两种宿主的状态和策略，无需 niri、PTY、网络或模型。
use ab_core::{
    Caller::{Agent, Manual},
    Catalog, Recipe, Requirement,
    capability::{Evidence, sequence_outputs, step_args_with, verify_result},
};
use serde_json::{Value, json};

fn source(key: &str) -> String {
    let data: Value = serde_json::from_str(include_str!("cases.json")).unwrap();
    data["sources"][key].as_str().unwrap().into()
}

fn catalog(names: &[&str]) -> Catalog {
    let mut c = Catalog::default();
    for key in names {
        let r = Recipe::parse(&source(key)).unwrap();
        if r.launch.is_some() {
            c.apps.push(r);
        } else {
            c.descriptions.push(r);
        }
    }
    c
}

#[derive(Clone, Copy)]
enum Host {
    Desktop,
    Server,
}

impl Host {
    fn offers(self, app: &Recipe, id: &str, methods: &[&str]) -> bool {
        (matches!(self, Host::Desktop) || matches!(id, "insert" | "normal"))
            && app.requirements(id).is_some_and(|reqs| {
                reqs.iter().all(|r| match r {
                    Requirement::Call {
                        executor: "ab.bridge@1",
                        method,
                    } => methods.contains(method),
                    Requirement::Read {
                        provider: "ab.bridge@1",
                        field,
                    } => methods.contains(&"state.get") && matches!(*field, "mode" | "modified"),
                    _ => false,
                })
            })
    }
}

#[test]
fn vim_on_desktop_and_headless_server() {
    let catalog = catalog(&["vim"]);
    let vim = catalog.terminal("vim.basic").unwrap();
    assert_eq!(
        vim.source_digest,
        "355c5f8bd6e470f63c8dd698d67ff4a16a85b4de8c009fb464211a6e0015784a"
    );
    assert_eq!(vim.definition.as_ref().unwrap()["revision"], 4);
    assert!(vim.declared_actions().any(|a| a.id == "save"));
    assert_eq!(vim.needed("save")["ab.bridge@1"], ["mode", "modified"]);
    let methods = ["state.get", "input.key", "document.save"];
    for host in [Host::Desktop, Host::Server] {
        for (mode, action, key, next) in [
            ("normal", "insert", "A", "insert"),
            ("insert", "normal", "B", "normal"),
        ] {
            let state = vim.project_state(
                &json!({"ab.bridge@1":{"mode":mode,"modified":true,"buffer":8,"secret":"x"}}),
            );
            assert_eq!(vim.bound(key), Some(action));
            let candidates = vim
                .available_actions(&state, Manual)
                .filter(|a| host.offers(vim, a.id, &methods))
                .collect::<Vec<_>>();
            assert!(candidates.iter().any(|a| a.id == action));
            assert!(vim.action_for(mode, &state, Manual).is_none());
            assert_eq!(
                candidates.iter().any(|a| a.id == "save"),
                mode == "normal" && matches!(host, Host::Desktop)
            );
            if matches!(host, Host::Server) {
                assert_eq!(candidates.len(), 1);
            }
            let menu = json!(candidates).to_string();
            for hidden in [
                "bindings", "executor", "key", "verify", "run", "method", "buffer",
            ] {
                assert!(!menu.contains(hidden), "{menu}");
            }
            let ctx = vim.context_for(&state, |id| host.offers(vim, id, &methods));
            assert_eq!(ctx["state"], json!({"mode":mode}));
            assert_eq!(
                ctx["actions"],
                json!({(action):vim.action_for(action,&state,Agent).unwrap().label})
            );
            assert!(
                vim.prepare_action("save", &json!({}), &state, Agent)
                    .is_err()
            );
            assert!(
                vim.prepare_action(action, &json!({"key":"x"}), &state, Manual)
                    .is_err()
            );
            let plan = catalog
                .plan("vim", action, &json!({}), &state, Manual, |r, id| {
                    host.offers(r, id, &methods)
                })
                .unwrap();
            assert_eq!(
                plan.template["spec"]["run"],
                *vim.resolve(key, &state).unwrap()
            );
            let verify = |e| verify_result(&plan.template, &plan.args, e, &json!({}));
            assert!(verify(Evidence::Receipt(true)).is_err());
            assert!(verify(Evidence::State(&state)).is_err());
            assert!(verify(Evidence::State(&json!({"mode":next}))).is_ok());
            assert!(
                catalog
                    .plan("vim", action, &json!({}), &state, Manual, |_, _| false)
                    .is_err()
            );
            for supported in [&["state.get"][..], &["input.key"], &[]] {
                assert!(
                    catalog
                        .plan("vim", action, &json!({}), &state, Manual, |r, id| host
                            .offers(r, id, supported))
                        .is_err()
                );
                assert_eq!(
                    vim.context_for(&state, |id| host.offers(vim, id, supported))["actions"],
                    json!({})
                );
            }
        }
    }
    for mode in [json!(null), json!(true), json!(1), json!("visual")] {
        let state = vim.project_state(&json!({"ab.bridge@1":{"mode":mode,"modified":1}}));
        assert_eq!(state, json!({}));
        assert_eq!(vim.available_actions(&state, Manual).count(), 0);
        assert_eq!(vim.context(&state)["actions"], json!({}));
        assert!(vim.resolve("A", &state).is_none());
    }
    let insert = json!({"mode":"insert"});
    assert!(vim.action_for("dictate", &insert, Manual).is_some());
    assert!(
        !vim.manual_bindings(&insert)
            .any(|(_, id, _)| id == "dictate")
    );
    let normal = json!({"mode":"normal","modified":true});
    let remap = Recipe::parse(
        &source("vim").replace("key: A}, action: insert", "key: R3}, action: insert"),
    )
    .unwrap();
    assert!(remap.resolve("A", &normal).is_none());
    assert_eq!(vim.resolve("A", &normal), remap.resolve("R3", &normal));
    assert_eq!(
        vim.action_for("insert", &normal, Manual),
        remap.action_for("insert", &normal, Manual)
    );
    assert_eq!(vim.context(&normal), remap.context(&normal));
}

#[test]
fn legacy_and_identity_conflicts() {
    let mut c = catalog(&["legacy"]);
    let top = c.terminal("top").unwrap();
    let state = json!({"mode":"main"});
    assert_eq!(
        top.resolve_action("quit", &state, Agent),
        top.resolve("B", &state)
    );
    assert!(top.action_for("quit", &state, Agent).is_some());
    assert!(
        top.prepare_action("quit", &json!({}), &state, Manual)
            .is_ok()
    );
    assert!(
        top.prepare_action("quit", &json!({"key":"q"}), &state, Manual)
            .is_err()
    );
    c.apps.push(Recipe::parse(&source("legacy")).unwrap());
    assert!(c.recipe("top").is_none());
    assert!(c.terminal("top").is_none());
    let d = catalog(&["vim", "vim"]);
    assert!(d.template("vim", "insert", false).is_err());
}

#[test]
fn parameters_and_state_dependencies() {
    let mut c = catalog(&["audio"]);
    let audio = c.recipe("audio").unwrap();
    let state = json!({"connected":true});
    let info = audio.action_for("set_volume", &state, Agent).unwrap();
    assert_eq!(info.implements, Some("audio.set_volume"));
    assert_eq!(info.parameters.unwrap()["volume"]["max"], 100);
    assert_eq!(
        audio.context_for(&state, |_| false)["parameters"],
        json!({})
    );
    assert!(audio.form_for(&json!({}), |_| true).unwrap().is_empty());
    let node = c.template("audio", "set_volume", true).unwrap();
    for (volume, ok) in [(json!(0), true), (json!("0"), false), (json!(1), false)] {
        assert_eq!(
            verify_result(
                &node,
                &json!({"volume":0}),
                Evidence::State(&json!({"volume":volume})),
                &json!({})
            )
            .is_ok(),
            ok
        );
    }
    let text = r#"---
version: 2
id: preset
revision: 1
kind: service
state:
  level: {provider: prefs@1, field: value, type: integer, min: 0, max: 100}
actions:
  apply:
    label: 应用
    run:
      type: sequence
      steps:
        - {target: audio, revision: 1, action: set_volume, args: {volume: {state: level}}}
bindings: []
---
"#;
    c.descriptions.push(Recipe::parse(text).unwrap());
    let app = c.recipe("preset").unwrap();
    assert_eq!(app.needed("apply")["prefs@1"], ["value"]);
    for bad in [json!({}), json!({"level":false}), json!({"level":101})] {
        assert!(app.action_for("apply", &bad, Manual).is_none());
        assert!(app.prepare("apply", &json!({}), &bad, false).is_err());
    }
    let state = app.project_state(&json!({"prefs@1":{"value":0}}));
    let plan = c
        .plan("preset", "apply", &json!({}), &state, Manual, |_, _| true)
        .unwrap();
    assert_eq!(
        ab_core::capability::step_args(&plan.template, 0, &plan.args, &state, &[]).unwrap(),
        json!({"volume":0})
    );
}

#[test]
fn portable_pipeline_and_managed_outputs() {
    let c = catalog(&["pipeline", "ffmpeg", "copy", "compressor"]);
    let source = json!({"source":{"resource":"video","handle":"input"}});
    let state = json!({});
    let forms = c
        .recipe("compressor")
        .unwrap()
        .form_for(&state, |_| true)
        .unwrap();
    assert_eq!(forms[0]["fields"][1]["presentation"], "segmented");
    assert_eq!(forms[0]["fields"][1]["spec"]["default"], "standard");
    assert!(!forms[0].to_string().contains("ffmpeg"));
    let mut previous = None;
    for host in [Host::Desktop, Host::Server] {
        let local_handle = match host {
            Host::Desktop => "desktop_view",
            Host::Server => "server_view",
        };
        let plan = |same| {
            c.plan("archive", "start", &source, &state, Manual, |app, id| {
                app.requirements(id).unwrap().iter().all(|req| match req {
                    Requirement::Sequence
                    | Requirement::Call {
                        executor: "process.argv@1",
                        method: "run",
                    }
                    | Requirement::Program("ffmpeg" | "cp")
                    | Requirement::Probe("ffprobe" | "stat") => true,
                    Requirement::SameBytes => same,
                    _ => false,
                })
            })
        };
        assert!(plan(false).is_err());
        let planned = plan(true).unwrap();
        let node = &planned.template;
        let form = c
            .recipe("archive")
            .unwrap()
            .form_for(&state, |_| true)
            .unwrap();
        let snapshot = json!([node, planned.args, form]);
        if let Some(prev) = previous.replace(snapshot.clone()) {
            assert_eq!(snapshot, prev);
        }
        let encode = ab_core::capability::step_args(node, 0, &planned.args, &state, &[]).unwrap();
        assert_eq!(encode["quality"], "standard");
        let output = json!({"output":{"resource":"video","handle":"encoded"}});
        let verify = |sample: &Value| {
            verify_result(
                &node["children"][0],
                &encode,
                Evidence::Probe {
                    output: sample,
                    same_bytes: None,
                },
                &output,
            )
        };
        for invalid in [
            json!(false),
            json!(0),
            json!("01"),
            json!(1.1),
            json!("+1"),
            json!("1x"),
            json!("9223372036854775808"),
        ] {
            assert!(
                verify(&json!({"streams":[{"codec_name":"h264","nb_read_packets":invalid}]}))
                    .is_err()
            );
        }
        assert!(
            verify(&json!({"streams":{"0":{"codec_name":"h264","nb_read_packets":1}}})).is_err()
        );
        assert!(verify(&json!({"streams":[{"codec_name":"vp9","nb_read_packets":1}]})).is_err());
        let mut results = vec![
            verify(&json!({"streams":[{"codec_name":"h264","nb_read_packets":"1"}]})).unwrap(),
        ];
        assert!(sequence_outputs(node, &results).is_err());
        assert!(
            step_args_with(node, 1, &source, &state, &results, |_, _, _| Err(
                "未授权".into()
            ))
            .is_err()
        );
        let args = step_args_with(node, 1, &source, &state, &results, |i, field, resource| {
            assert_eq!((i, field), (0, "output"));
            assert_eq!(resource, &output["output"]);
            Ok(json!({"resource":"file","handle":local_handle}))
        })
        .unwrap();
        assert_eq!(args["original"]["handle"], local_handle);
        assert_eq!(args["variant"], "backup");
        let duplicate = json!({"duplicate":{"resource":"file","handle":"copy"}});
        let probe = |same_bytes| {
            verify_result(
                &node["children"][1],
                &args,
                Evidence::Probe {
                    output: &json!({"bytes":20}),
                    same_bytes,
                },
                &duplicate,
            )
        };
        assert!(probe(None).is_err());
        assert!(probe(Some(false)).is_err());
        results.push(probe(Some(true)).unwrap());
        assert_eq!(
            sequence_outputs(node, &results).unwrap(),
            json!({"compressed":output["output"],"backup_file":duplicate["duplicate"]})
        );
        results[1]["extra"] = json!(true);
        assert!(sequence_outputs(node, &results).is_err());
        let compressor = c.template("compressor", "compress", true).unwrap();
        assert_eq!(
            sequence_outputs(&compressor, &results[..1]).unwrap(),
            output
        );
    }
}

#[test]
fn changed_dependency_and_conflicting_bridge() {
    let mut c = catalog(&["pipeline", "ffmpeg", "copy"]);
    let plan = c
        .plan(
            "archive",
            "start",
            &json!({"source":{"resource":"video","handle":"original"}}),
            &json!({}),
            Manual,
            |_, _| true,
        )
        .unwrap();
    assert!(plan.matches_catalog(&c));
    // 修订号没有变化时，内容变化也必须让旧计划失效。
    c.descriptions[0] = Recipe::parse(&(source("ffmpeg") + "更新说明\n")).unwrap();
    assert!(!plan.matches_catalog(&c));
    c.descriptions.clear();
    assert!(!plan.matches_catalog(&c));

    let mut c = catalog(&["vim"]);
    let other = source("vim")
        .replace("id: vim\n", "id: another\n")
        .replace("version: 1.0.2", "version: 1.0.3");
    c.apps.push(Recipe::parse(&other).unwrap());
    assert!(c.bridge_plan().is_err());
    assert!(c.terminal("vim").is_none());
}

#[test]
fn receipt_must_be_declared_and_return_fields_exact() {
    let text = r#"---
version: 2
id: demo
revision: 1
kind: service
actions:
  check:
    label: 检查
    returns: {count: {type: integer, min: 0}}
    run: {type: call, executor: demo@1, method: check}
    verify: {receipt: true, timeout_ms: 100}
bindings: []
---
"#;
    let c = Catalog {
        descriptions: vec![Recipe::parse(text).unwrap()],
        ..Default::default()
    };
    let node = c.template("demo", "check", false).unwrap();
    let verify =
        |ok, output: &Value| verify_result(&node, &json!({}), Evidence::Receipt(ok), output);
    assert!(verify(true, &json!({"count":0})).is_ok());
    assert!(verify(false, &json!({"count":0})).is_err());
    for invalid in [
        json!({}),
        json!({"count":false}),
        json!({"count":-1}),
        json!({"count":0,"other":0}),
    ] {
        assert!(verify(true, &invalid).is_err());
    }
}

#[test]
fn desktop_vim_revision_keeps_semantics_but_invalidates_approval() {
    // 用共享来源派生 DE 当前版本，独立检出时用实测摘要核对完整文件。
    let baseline = catalog(&["vim"]);
    let desktop_text = source("vim")
        .replace("revision: 4", "revision: 5")
        .replace("version: 1.0.2", "version: 1.0.3");
    let app = Recipe::parse(&desktop_text).unwrap();
    assert_eq!(
        app.source_digest,
        "47dc4607df9b0cd7a8f9d8ae4a1b0e93fba3b94620144de8558c8094644a1ee4"
    );
    let desktop = Catalog {
        apps: vec![app],
        ..Default::default()
    };
    assert_eq!(
        desktop.bridge_plan().unwrap()["org.ab.vim"][0]["version"],
        "1.0.3"
    );
    let old = baseline.recipe("vim").unwrap();
    let new = desktop.recipe("vim").unwrap();
    for (mode, id) in [("normal", "insert"), ("insert", "normal")] {
        let state = json!({"mode":mode,"modified":true});
        assert_eq!(old.context(&state), new.context(&state));
        assert_eq!(
            old.available_actions(&state, Manual).collect::<Vec<_>>(),
            new.available_actions(&state, Manual).collect::<Vec<_>>()
        );
        for host in [Host::Desktop, Host::Server] {
            let allow =
                |r: &Recipe, action: &str| host.offers(r, action, &["input.key", "state.get"]);
            let before = baseline
                .plan("vim", id, &json!({}), &state, Manual, allow)
                .unwrap();
            let after = desktop
                .plan("vim", id, &json!({}), &state, Manual, allow)
                .unwrap();
            assert_eq!(before.template["spec"], after.template["spec"]);
            assert!(!before.matches_catalog(&desktop));
            assert_eq!(after.template["revision"], 5);
        }
    }
}
