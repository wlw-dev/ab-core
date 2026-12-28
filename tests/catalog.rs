use ab_core::{Catalog, Recipe, Route, route};
use serde_json::json;
use std::fs;

const APP: &str = "---
version: 1
id: top
kind: tui
match: [top]
launch: {title: 进程, argv: [top], requires: [top]}
actions:
  quit: {label: 退出, when: {mode: main}, run: {type: key, key: q}}
bindings:
  - {trigger: {kind: press, key: B}, action: quit}
---
进程列表
";

#[test]
fn only_global_controls() {
    for k in ["A", "B", "X", "Y", "UP"] {
        assert_eq!(route(k, false), Route::Application);
    }
    for k in ["LB", "RB", "LT", "RT", "MENU", "START", "SELECT"] {
        assert!(Recipe::parse(&APP.replace("key: B", &format!("key: {k}"))).is_err());
    }
    assert_eq!(route("MENU", true), Route::Launcher);
    assert_eq!(route("RT", true), Route::Dictate);
    assert_eq!(route("RT", false), Route::Agent);
}

#[test]
fn isolated_actions() {
    let p = Recipe::parse(APP).unwrap();
    let state = json!({"mode":"main"});
    assert_eq!(p.resolve("B", &state).unwrap()["key"], "q");
    assert!(p.resolve("B", &json!({})).is_none());
    for k in ["fn:B", "A", "MENU"] {
        assert!(p.resolve(k, &state).is_none())
    }
    assert_eq!(p.context(&state)["actions"], json!({}));
    assert!(!p.context(&state).to_string().contains("key"));
}

#[test]
fn scan_changes() {
    let dir = std::env::temp_dir().join(format!("ab-catalog-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    fs::write(dir.join("a.abr"), APP).unwrap();
    fs::write(
        dir.join("b.abr"),
        APP.replace("id: top", "id: vim")
            .replace("match: [top]", "match: [vim, vim.basic]")
            .lines()
            .filter(|s| !s.starts_with("launch:"))
            .collect::<Vec<_>>()
            .join("\n"),
    )
    .unwrap();
    fs::write(dir.join("bad.abr"), "broken").unwrap();
    fs::write(dir.join("ignored.desktop"), APP).unwrap();
    let old = dir.join("old.abm");
    fs::write(&old, APP).unwrap();
    assert!(Recipe::read(&old).is_err());
    fs::write(dir.join("legacy.profile"), APP).unwrap();
    fs::write(dir.join(".hidden.abr"), APP).unwrap();
    let first = Catalog::scan(&dir).unwrap();
    assert_eq!(first.apps.len(), 1);
    assert_eq!(first.skipped.len(), 1);
    assert_eq!(first.descriptions.len(), 1);
    assert_eq!(first.terminal("vim.basic").unwrap().id, "vim");
    assert_eq!(first.terminal("top").unwrap().id, "top");
    assert!(first.terminal("ssh").is_none());
    fs::write(dir.join("alias.abr"), APP.replace("id: top", "id: other")).unwrap();
    assert!(Catalog::scan(&dir).unwrap().terminal("top").is_none());
    fs::remove_file(dir.join("alias.abr")).unwrap();
    fs::write(dir.join("same.abr"), APP.replace("id: top", "id: vim")).unwrap();
    assert!(Catalog::scan(&dir).unwrap().terminal("vim").is_none());
    fs::remove_file(dir.join("same.abr")).unwrap();
    fs::write(dir.join("dup.abr"), APP).unwrap();
    assert!(Catalog::scan(&dir).unwrap().apps.is_empty());
    fs::remove_file(dir.join("a.abr")).unwrap();
    assert_eq!(Catalog::scan(&dir).unwrap().apps.len(), 1);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn reject_bad_launch() {
    assert!(Recipe::parse(&APP.replace("argv: [top]", "argv: [other]")).is_err());
    assert!(Recipe::parse(&APP.replace("id: top", "id: ../foo")).is_err());
    assert!(Recipe::parse(&" ".repeat(65537)).is_err());
}
