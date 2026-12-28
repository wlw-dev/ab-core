//! 只测本机目录扫描、内存查表和最小上下文，不把测试数据当作整机性能。
use ab_core::Catalog;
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
    println!(
        "{} 份描述，首次导入 {:?}，100 万次内存动作解析 {:?}，上下文 {} 字节",
        catalog.apps.len() + catalog.descriptions.len(),
        loaded,
        elapsed,
        vim.context(&state).to_string().len()
    );
}
