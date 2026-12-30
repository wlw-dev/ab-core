//! Linux、Android 与远端发现使用相同的纯数据；无平台 SDK。
use ab_core::{Catalog, Recipe, directory::*};
use serde_json::Value;

fn browser(source: &str, id: &str) -> NativeEntry {
    NativeEntry {
        source: source.into(),
        id: id.into(),
        name: "浏览器".into(),
        icon: Some("browser".into()),
        capabilities: ["launch".into()].into(),
        recipe: None,
    }
}
fn key(node: &str, source: &str, id: &str) -> EntryKey {
    EntryKey {
        node: node.into(),
        origin: Origin::Native(source.into()),
        id: id.into(),
    }
}

#[test]
fn local_remote_and_reinstall() {
    let mut directory = AppDirectory::default();
    let empty = Catalog::default();
    let linux = browser("linux.system", "browser.desktop");
    let android = browser("android.personal", "browser/Main");
    let apps = [
        linux.clone(),
        linux.clone(),
        browser("linux.flatpak", "browser.desktop"),
        browser("linux.system", "another.desktop"),
        browser("linux.system", "browser.private.desktop"),
    ];
    directory.replace_node("desktop", &empty, apps, []).unwrap();
    directory
        .replace_node(
            "phone",
            &empty,
            [android, browser("android.personal", "browser/Private")],
            [],
        )
        .unwrap();
    directory
        .replace_node("server", &empty, [linux.clone()], [])
        .unwrap();
    assert_eq!(directory.entries().count(), 7);
    assert!(
        directory
            .entries()
            .all(|(_, e)| e.name == "浏览器" && e.recipe(&empty).is_none())
    );
    let local_key = key("desktop", "linux.system", "browser.desktop");
    let remote = directory
        .select(&key("server", "linux.system", "browser.desktop"))
        .unwrap();
    let local = directory.select(&local_key).unwrap();
    directory.disconnect("server");
    assert!(directory.resolve(&remote).is_none());
    directory
        .replace_node("server", &empty, [linux.clone()], [])
        .unwrap();
    assert!(directory.resolve(&remote).is_none());
    assert_eq!(
        directory.resolve(&local).unwrap().icon.as_deref(),
        Some("browser")
    );
    let mut renamed = linux.clone();
    renamed.name = "Browser".into();
    directory
        .replace_node("desktop", &empty, [renamed], [])
        .unwrap();
    assert!(directory.resolve(&local).is_none());
    let fresh = directory.select(&local_key).unwrap();
    assert_eq!(directory.resolve(&fresh).unwrap().name, "Browser");
    directory.replace_node("desktop", &empty, [], []).unwrap();
    assert!(directory.select(&local_key).is_none());
    directory
        .replace_node("desktop", &empty, [linux], [])
        .unwrap();
    assert!(directory.resolve(&fresh).is_none());
    let new_selection = directory.select(&local_key).unwrap();
    assert!(
        directory
            .replace_node("desktop", &empty, [browser("", "bad")], [])
            .is_err()
    );
    assert!(directory.resolve(&new_selection).is_none());
    assert_eq!(directory.entries().count(), 3);
}

#[test]
fn only_verified_links_enhance_native_entries() {
    let cases: Value = serde_json::from_str(include_str!("cases.json")).unwrap();
    let copy = Recipe::parse(cases["sources"]["copy"].as_str().unwrap()).unwrap();
    let text = "---\nversion: 2\nrevision: 1\nid: browser\nkind: application\ninterface: gui\nmatch: [browser]\nlaunch: {title: 浏览器, requires: [browser], argv: [browser]}\nactions:\n  open: {label: 打开网址, parameters: {url: {type: string}}, run: {type: call, executor: browser@1, method: open}}\nbindings: []\n---\n";
    let app = Recipe::parse(text).unwrap();
    let mut native = browser("linux.system", "browser");
    native.recipe = Some((&app).into());
    let mut catalog = Catalog {
        apps: vec![app, copy],
        ..Default::default()
    };
    let mut dir = AppDirectory::default();
    let key = key("desktop", "linux.system", "browser");
    dir.replace_node(
        "desktop",
        &catalog,
        [native.clone(), browser("linux.flatpak", "browser")],
        ["copy", "browser"],
    )
    .unwrap();
    assert_eq!(dir.entries().count(), 3);
    assert!(
        dir.entries()
            .any(|(k, e)| k.origin == Origin::Recipe
                && e.recipe(&catalog).unwrap().kind == "virtual")
    );
    let selected = dir.select(&key).unwrap();
    let entry = dir.resolve(&selected).unwrap();
    assert!(entry.capabilities.contains("launch"));
    assert!(entry.recipe(&catalog).unwrap().action("open").is_some());
    assert!(entry.recipe(&Catalog::default()).is_none());
    let changed = Recipe::parse(&text.replace("打开网址", "访问网址")).unwrap();
    let mut stale = native.clone();
    stale.recipe = Some((&changed).into());
    stale.capabilities.insert("open".into());
    for (reports, expected) in [
        (
            vec![native.clone(), stale.clone(), native.clone()],
            Association::Conflict,
        ),
        (vec![stale.clone()], Association::MissingOrInvalid),
        (vec![browser("linux.system", "browser")], Association::None),
    ] {
        dir.replace_node("desktop", &catalog, reports, []).unwrap();
        let e = dir.resolve(&dir.select(&key).unwrap()).unwrap();
        assert_eq!(e.association, expected);
        assert!(e.capabilities.contains("launch"));
        assert!(e.recipe(&catalog).is_none());
        if expected == Association::Conflict {
            assert!(!e.capabilities.contains("open"));
        }
    }
    catalog.apps.push(changed);
    for c in [&catalog, &Catalog::default()] {
        dir.replace_node("desktop", c, [native.clone()], [])
            .unwrap();
        assert_eq!(
            dir.entries().next().unwrap().1.association,
            Association::MissingOrInvalid
        );
    }
}
