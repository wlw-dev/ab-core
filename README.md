# AB Core

[AB Manuscript](https://github.com/wlw-dev/ab-manuscript) 的 Rust 运行时。首个宿主是为 Linux 掌机设计的 [AB DE](https://github.com/wlw-dev/ab-de)。核心不依赖窗口管理器、模型服务或图形库。

- `Catalog::scan` 按文件名排序，读取指定目录第一层的普通 .abm 文件。只列出含 launch 的应用。跳过隐藏文件和软链接。无入口的描述保留在 descriptions，供前台匹配。冲突 ID 全部停用。
- `Catalog::terminal` 以宿主核实的可执行文件基名精确匹配 TUI 或 CLI，未知或多个候选都不启用动作。
- `Manuscript::resolve` 在当前应用中按状态查找动作。无匹配就不操作。支持普通层、Fn 层与轮盘槽位。
- `Manuscript::context` 只导出说明、模式与显式公开的动作，不包含键表和执行参数。
- `route` 将 Menu、LB、RB、LT、RT 分给宿主。A、B、X、Y 始终属于当前应用或启动器，Start 与 Select 留空。

```sh
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
```

## 设计边界

仅扫描用户信任的本地目录。扫描会解析源描述，但不会启动软件、安装依赖或执行命令。宿主负责在导入时做完整校验、授权、核对焦点并限定执行器。本版支持独立基础 Manuscript，尚未实现个人层合并和磁盘分区缓存。解析后的对象可复用，按键不需要重读文件。

MIT 许可。
