//! 手动面板能读到当前绑定，不改变助手的公开动作集合。
use ab_core::Recipe;
use serde_json::json;

#[test]
fn local_actions_follow_state_and_remapping() {
    let text = r#"---
version: 1
id: test
kind: tui
match: [test]
actions:
  write: {label: 保存文稿, when: {dirty: true}, run: {type: key, key: Save}}
  view: {label: 查看, agent: true, when: {}, run: {type: key, key: Open}}
bindings:
  - {trigger: {kind: press, key: X, layer: fn}, action: write}
  - {trigger: {kind: press, key: A}, action: view}
---
"#;
    for key in ["X", "Y"] {
        let app = Recipe::parse(&text.replace("key: X", &format!("key: {key}"))).unwrap();
        let dirty = json!({"dirty":true});
        let trigger = format!("fn:{key}");
        assert!(
            app.manual_bindings(&dirty)
                .any(|b| b == (trigger.as_str(), "write", "保存文稿"))
        );
        assert_eq!(app.manual_bindings(&json!({})).count(), 1);
        assert_eq!(app.manual_bindings(&json!({"dirty":false})).count(), 1);
        let context = app.context(&dirty);
        assert_eq!(context["actions"], json!({"view":"查看"}));
        assert!(!context.to_string().contains(&trigger));
    }
}
