# AB Core

[接入指南与验收记录](docs/integration.md) · [可运行的双宿主示例](examples/shared.rs)

[AB Recipe](https://github.com/wlw-dev/ab-recipe) 的跨平台 Rust 库。桌面、无头服务和移动宿主可以分别嵌入。首个宿主是 [AB DE](https://github.com/wlw-dev/ab-de)。核心不依赖窗口管理器、模型服务或图形库。

- `directory::AppDirectory` 合并节点上的原生入口和宿主选定的 Recipe 启动项。按节点、来源和入口 ID 区分身份。普通应用无需 Recipe，系统启动对象留在宿主。
- `Recipe::available_actions` 和 `action_for` 按状态和 `Caller` 投影动作 ID、标签、语义和参数。宿主用 `requirements` 筛选，用 `prepare_action` 校验实参。组合使用 `Catalog::plan` 逐层检查。授权、执行和结果采集在目标宿主完成。
- `Catalog::scan` 按文件名排序，读取指定目录第一层的普通 .abr 文件。apps 只列出含 launch 的应用。跳过隐藏文件和软链接。无入口的描述保留在 descriptions，供前台匹配。冲突 ID 全部停用。
- `Catalog::terminal` 以宿主核实的可执行文件基名精确匹配 TUI 或 CLI，未知或多个候选都不启用动作。
- `Recipe::resolve` 在当前应用中按状态查找动作。无匹配就不操作。支持普通层、Fn 层与轮盘槽位。
- `Recipe::context` 导出手册、公开状态、公开动作和相应参数约束。`context_for` 允许宿主进一步筛选动作。键表、实际调用值与执行配置留在本地。
- `route` 将 Menu、LB、RB、LT、RT 分给宿主，LT + B 请求关闭当前窗口。单按 A、B、X、Y 仍交给当前应用或启动器，Start 与 Select 留空。

```sh
cargo run --locked --example shared
cargo fmt --check
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
```

## 设计边界

`Catalog::scan` 仅用于用户信任的本地目录。扫描会解析源描述，但不会启动软件、安装依赖或执行命令。Core 检查描述和跨文件引用。宿主还须审批来源、绑定目标、逐次授权并限定执行器。本版支持独立基础 Recipe，尚未实现个人层合并和磁盘分区缓存。解析后的对象可复用，按键不需要重读文件。

MIT 许可。

## Recipe 0.3

文件 version 2 将静态定义和运行实例分开。共享核心只产生数据。

- `Recipe::needed` 对条件依赖按提供者分组。`prepare` 校验调用来源、状态和实参，填入默认值。`form` 投影动作及参数次序。summary、manual 与显式公开的状态及参数可进入上下文，ui 和执行器配置留在本机。
- `Catalog::template` 按精确修订展开组合，再用 `capability::step_args` 解析已验证的结果。导入阶段拒绝循环、越权公开和类型越界。组合不能授予任何新权限。命名步骤参数在导入时转换为数字引用，组合的返回字段保留显式 `from` 映射。受管结果的 `carrier: file` 允许模拟文件视图。实际交付用 `step_args_with` 接入宿主的文件核验和句柄重签。宿主执行探针和可选的 `same_bytes` 内容校验，Core 通过 `verify_result` 检查证据，用 `sequence_outputs` 投影结果。
- `Catalog::bridge_plan` 按组件 ID 合并精确版本约束。宿主选择可信源、校验签名、安装与握手。`source_digest` 是原文件字节的 SHA-256，只能用于比对独立审批记录。
- `process.argv@1` 校验资源槽、封闭枚举、输出后缀和 JSON 断言。程序、资源、调用范围和证据来源由宿主核验。

多仓库工作区从 ab-recipe 运行 `python3 fixtures/build.py` 刷新共享正反例。运行 `cargo run --release --locked --example measure -- ../ab-de/session/recipes` 测量目录导入和纯内存解析。基准不含状态采集、窗口系统或执行器。
