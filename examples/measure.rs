//! 只测本机目录扫描、内存查表和最小上下文，不把测试数据当作整机性能。
use ab_core::{
    Caller, Catalog,
    directory::{AppDirectory, NativeEntry},
};
use serde_json::json;
use std::{hint::black_box, path::Path, time::Instant};
fn main() {
    let dir = std::env::args().nth(1).unwrap();
    let start = Instant::now();
    let catalog = Catalog::scan(Path::new(&dir)).unwrap();
    assert!(catalog.skipped.is_empty());
    let loaded = start.elapsed();
    let vim = catalog.terminal("vim").unwrap();
    let state = json!({"mode":"normal"});
    let t = Instant::now();
    for _ in 0..1_000_000 {
        black_box(vim.resolve(black_box("A"), black_box(&state)).unwrap());
    }
    let elapsed = t.elapsed();
    let t = Instant::now();
    for _ in 0..1_000_000 {
        black_box(
            vim.action_for(black_box("insert"), black_box(&state), Caller::Manual)
                .unwrap(),
        );
    }
    let by_id = t.elapsed();
    let mut dir = AppDirectory::default();
    let entries = (0..1000)
        .map(|i| NativeEntry {
            id: format!("app{i}"),
            source: "system".into(),
            name: "示例".into(),
            icon: None,
            capabilities: ["launch".into()].into(),
            recipe: None,
        })
        .collect::<Vec<_>>();
    let t = Instant::now();
    dir.replace_node("local", &catalog, entries, []).unwrap();
    let merge = t.elapsed();
    assert_eq!(dir.entries().count(), 1000);
    println!(
        "{} 份描述，首次导入 {:?}，100 万次内存动作解析 {:?}，上下文 {} 字节",
        catalog.apps.len() + catalog.descriptions.len(),
        loaded,
        elapsed,
        vim.context(&state).to_string().len()
    );
    println!("100 万次按 ID 查询 {by_id:?}，合并 1000 个原生入口 {merge:?}");
}
