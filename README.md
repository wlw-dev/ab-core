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

## Manuscript 0.3

文件 version 2 将静态定义和运行实例分开。共享核心只产生数据。

- `Manuscript::needed` 对条件依赖按提供者分组。`prepare` 校验调用来源、状态和实参，填入默认值。`form` 投影动作及参数次序。summary、manual 与显式公开的状态及参数可进入上下文，ui 和执行器配置留在本机。
- `Catalog::template` 按精确修订展开组合，再用 `capability::step_args` 解析已验证的结果。导入阶段拒绝循环、越权公开和类型越界。组合不能授予任何新权限。
- `Catalog::bridge_plan` 按组件 ID 合并精确版本约束。宿主选择可信源、校验签名、安装与握手。`source_digest` 是原文件字节的 SHA-256，只能用于比对独立审批记录。
- `process.argv@1` 校验资源槽、封闭枚举、输出后缀和 JSON 断言。程序、资源、调用范围和实际验证由宿主核验。

多仓库工作区从 ab-manuscript 运行 `python3 fixtures/build.py` 刷新共享正反例。运行 `cargo run --release --locked --example measure -- ../ab-de/session/manuscripts` 测量目录导入和纯内存解析。基准不含状态采集、窗口系统或执行器。
