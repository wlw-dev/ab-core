//! 运行 cargo run --locked --example shared。只用随仓夹具，不连接真实节点。
use ab_core::{
    Caller::Manual,
    Catalog, Recipe, Requirement,
    capability::{Evidence, verify_result},
    directory::{AppDirectory, NativeEntry},
};
use serde_json::{Value, json};

fn main() -> Result<(), String> {
    let fixtures: Value = serde_json::from_str(include_str!("../tests/cases.json")).unwrap();
    let vim = Recipe::parse(fixtures["sources"]["vim"].as_str().unwrap())?;
    let catalog = Catalog {
        apps: vec![vim],
        ..Default::default()
    };

    // 设备只上报自己核实过的入口，真实启动对象留在适配器。
    let mut directory = AppDirectory::default();
    for (node, source, id) in [
        ("phone", "android.personal", "browser/Main"),
        ("desktop", "linux.system", "browser.desktop"),
    ] {
        let browser = NativeEntry {
            source: source.into(),
            id: id.into(),
            name: "浏览器".into(),
            icon: None,
            capabilities: ["launch".into()].into(),
            recipe: None,
        };
        directory.replace_node(node, &Catalog::default(), [browser], [])?;
    }
    for (key, entry) in directory.entries() {
        println!("{} 的{}，入口 {}", key.node, entry.name, key.id);
    }

    // 模拟 Server 已核实的 Vim 实例，只有模式查询和按键方法。
    let app = catalog.terminal("vim").ok_or("前台应用不唯一")?;
    let state = app.project_state(&json!({"ab.bridge@1":{"mode":"normal"}}));
    let supported = |r: &Recipe, action: &str| {
        r.id == "vim"
            && matches!(action, "insert" | "normal")
            && r.requirements(action).is_some_and(|items| {
                items.iter().all(|item| {
                    matches!(
                        item,
                        Requirement::Read {
                            provider: "ab.bridge@1",
                            field: "mode"
                        } | Requirement::Call {
                            executor: "ab.bridge@1",
                            method: "input.key"
                        }
                    )
                })
            })
    };
    let menu = app
        .available_actions(&state, Manual)
        .filter(|action| supported(app, action.id))
        .collect::<Vec<_>>();
    println!("手动菜单 {}", json!(menu));
    let plan = catalog.plan("vim", "insert", &json!({}), &state, Manual, supported)?;

    // 实际交付前须再次核验权限、目标与状态。这里直接模拟同一实例的新鲜回读。
    let after = app.project_state(&json!({"ab.bridge@1":{"mode":"insert"}}));
    verify_result(
        &plan.template,
        &plan.args,
        Evidence::State(&after),
        &json!({}),
    )?;
    println!("回读模式 {}", after["mode"]);
    Ok(())
}
