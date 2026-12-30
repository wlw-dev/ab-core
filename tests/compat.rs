//! 直接消费 Recipe 导出的兼容矩阵，独立检出不要求其他仓库在场。
use ab_core::{
    Caller::{Agent, Manual},
    Catalog, Recipe,
    capability::{Evidence, sequence_outputs, verify_result},
    directory::{AppDirectory, NativeEntry, RecipeLink},
};
use serde_json::{Value, json};

fn cases() -> Value {
    serde_json::from_str(include_str!("cases.json")).unwrap()
}

fn recipe(data: &Value, spec: &Value) -> Recipe {
    let r = Recipe::parse(
        data["sources"][spec["source"].as_str().unwrap()]
            .as_str()
            .unwrap(),
    )
    .unwrap();
    assert_eq!(spec["sha256"], r.source_digest);
    assert_eq!(spec["revision"], r.definition.as_ref().unwrap()["revision"]);
    r
}

#[test]
fn vim_versions() {
    let data = cases();
    let case = &data["compat"]["vim"];
    let source = data["sources"]["vim"].as_str().unwrap();
    for v in case["versions"].as_array().unwrap() {
        let text = source
            .replace("revision: 4", &format!("revision: {}", v["revision"]))
            .replace(
                "version: 1.0.2",
                &format!("version: {}", v["bridge"].as_str().unwrap()),
            );
        let catalog = Catalog {
            descriptions: vec![Recipe::parse(&text).unwrap()],
            ..Default::default()
        };
        let r = catalog.recipe("vim").unwrap();
        assert_eq!(v["sha256"], r.source_digest);
        for (id, expected) in case["actions"].as_object().unwrap() {
            let action = r.action(id).unwrap();
            assert_eq!(action["run"]["method"], expected["method"]);
            assert_eq!(action["verify"], expected["verify"]);
        }
        for row in case["verification"].as_array().unwrap() {
            let id = row["action"].as_str().unwrap();
            let plan = catalog
                .plan(
                    "vim",
                    id,
                    &json!({}),
                    &case["actions"][id]["when"],
                    Manual,
                    |_, _| true,
                )
                .unwrap();
            let evidence = &row["evidence"];
            let observed = match evidence["receipt"].as_bool() {
                Some(ok) => Evidence::Receipt(ok),
                None => Evidence::State(&evidence["state"]),
            };
            assert_eq!(
                row["verified"],
                verify_result(&plan.template, &plan.args, observed, &json!({})).is_ok(),
                "{row}"
            );
        }
        for (key, action) in case["bindings"].as_object().unwrap() {
            assert_eq!(r.bound(key), action.as_str());
        }
        for row in case["availability"].as_array().unwrap() {
            let state = r.project_state(&json!({"ab.bridge@1":row["sample"]}));
            for (caller, field) in [(Manual, "manual"), (Agent, "agent")] {
                let ids = r
                    .available_actions(&state, caller)
                    .map(|a| a.id)
                    .collect::<Vec<_>>();
                assert_eq!(row[field], json!(ids), "{row}");
            }
            assert_eq!(row["public_state"], r.context(&state)["state"], "{row}");
            let remote: Vec<_> = r
                .available_actions(&state, Manual)
                .filter(|a| matches!(a.id, "normal" | "insert"))
                .map(|a| a.id)
                .collect();
            assert_eq!(row["remote_manual"], json!(remote));
        }
    }
}

#[test]
fn native_browser_entries() {
    let data = cases();
    let case = &data["compat"]["browser"];
    let browser = recipe(&data, case);
    assert!(browser.launch.is_none());
    let link = RecipeLink::from(&browser);
    let catalog = Catalog {
        descriptions: vec![browser],
        ..Default::default()
    };
    let mut dir = AppDirectory::default();
    for row in case["entries"].as_array().unwrap() {
        let [node, source, id]: [String; 3] = serde_json::from_value(row["key"].clone()).unwrap();
        let entry = NativeEntry {
            source,
            id,
            name: row["name"].as_str().unwrap().into(),
            icon: None,
            capabilities: serde_json::from_value(row["native"].clone()).unwrap(),
            recipe: None,
        };
        let mut entries = Vec::new();
        for kind in row["links"].as_array().unwrap() {
            let mut association = link.clone();
            if kind == "stale" {
                association.source_digest = "0".repeat(64);
            }
            entries.push(NativeEntry {
                recipe: Some(association),
                ..entry.clone()
            });
        }
        if entries.is_empty() {
            entries.push(entry);
        }
        dir.replace_node(&node, &catalog, entries, []).unwrap();
        let (_, app) = dir.entries().find(|(k, _)| k.node == node).unwrap();
        for (caller, field) in [(Manual, "manual"), (Agent, "agent")] {
            let mut ids = vec![];
            if let Some(r) = app.recipe(&catalog) {
                let state = r.project_state(&json!({"example.tabs@1":row["sample"]}));
                for a in r.available_actions(&state, caller) {
                    let capability = if a.id == "mute" { "tabs" } else { a.id };
                    if app.capabilities.contains(capability) {
                        ids.push(a.id.to_owned());
                    }
                }
            }
            assert_eq!(row[field], json!(ids), "{row}");
        }
    }
}

#[test]
fn pipeline_evidence() {
    let data = cases();
    let case = &data["compat"]["pipeline"];
    let mut catalog = Catalog::default();
    for source in case["sources"].as_array().unwrap() {
        let app = recipe(&data, source);
        assert_eq!(source["id"], app.id);
        if app.launch.is_some() {
            catalog.apps.push(app);
        } else {
            catalog.descriptions.push(app);
        }
    }
    let plan = catalog
        .plan(
            "archive",
            case["action"].as_str().unwrap(),
            &case["args"],
            &json!({}),
            Manual,
            |_, _| true,
        )
        .unwrap();
    let verify = |i: usize, e: &Value| {
        let step = &case["steps"][i];
        verify_result(
            &plan.template["children"][i],
            &step["args"],
            Evidence::Probe {
                output: &e["probe"],
                same_bytes: e["same_bytes"].as_bool(),
            },
            &step["outputs"],
        )
    };
    let results: Vec<_> = case["steps"]
        .as_array()
        .unwrap()
        .iter()
        .enumerate()
        .map(|(i, s)| verify(i, &s["evidence"]).unwrap())
        .collect();
    assert_eq!(
        sequence_outputs(&plan.template, &results).unwrap(),
        case["outputs"]
    );
    for bad in case["invalid_evidence"].as_array().unwrap() {
        assert!(
            verify(bad["step"].as_u64().unwrap() as usize, &bad["evidence"]).is_err(),
            "{bad}"
        );
    }
}
