# AB Core 整合计划 · 两个宿主共用的框架

**目标**　AB DE 与 AB Server 分别接入同一套应用语义。前者独立提供 Linux 桌面，后者可以无头运行。Client 通过 Server 获取可用动作。当前首个宿主为 DE，Server 接入属于本计划。Core 作为库独立测试与发布，不要求运行任一宿主。

以下勾选项表示 Core 的数据接口和模拟验收已完成，宿主实机接入单独验收。可直接运行 [接入示例](../examples/shared.rs)，详见[调用顺序](#调用顺序)。

## 移动端触屏与桌面多输入

AB Client 是纯触屏个人工作空间。DE 保留触屏、键盘和手柄。Core 按动作 ID、状态和调用来源处理请求，触屏面板可以消费未绑定物理键的手动动作。DE 的逻辑键表继续有效。界面输入方式不能改变助手公开范围、状态条件或权限。

验收时对同一个 Vim 实例状态分别模拟点按动作与 DE 逻辑键，核对解析出的动作和参数一致。另测没有物理绑定的动作仍可由宿主查询。软键盘、语音预览、手势冲突和主题渲染由各端管理。

## 首轮任务 · 两个宿主得到一致的 Vim 动作

- [x] 用同一份 Vim 描述核对 [Recipe 与目录接口](../src/lib.rs)及[能力校验](../src/capability.rs)。起点为 Recipe revision 4、org.ab.vim 1.0.2。先检查 `manual_bindings`、`context`、`needed` 和 `prepare` 的覆盖范围，缺什么才补什么。
- [x] 给宿主提供按稳定动作 ID 查询的结果。输入为已解析描述、已确认状态和调用来源。手动界面需要 ID、标签和必要的参数约束，允许无手柄的宿主使用。物理键位、按键序列和执行器配置不进入远端菜单。宿主再按所支持的方法、授权及目标筛选。
- [x] 保持手动展示、助手公开上下文、调用准备三条路径独立。助手只收到明确公开的状态、动作和参数。动作 ID 可见不产生调用权限。保持现有 DE 绑定和 v1 行为兼容，避免逐键解析文件。
- [x] 用同一输入分别模拟桌面与无头宿主。普通模式允许 `insert`、排除 `normal`，插入模式反过来。缺模式、错误类型、冲突应用身份时不猜测。覆盖手动可见且助手不可见的 `save`、改绑后动作 ID 不变、缺少所需方法时宿主能停用动作。

## 原生应用接入

与 Vim 任务并行。DE 和 Android Client 各自向操作系统发现入口。Core 只处理宿主提供的数据，允许 Client 在本机 Rust 层复用。保留 `Catalog::scan` 对可信 `.abr` 的现有约束，不要求为普通软件生成空描述。

- [x] 先交付纯数据示例、合并规则和测试。区分目标节点、入口来源、宿主提供的稳定入口标识、显示名称、可用能力和可选的 Recipe 关联。平台保留真实启动句柄，Core 不解析 `.desktop`、Android Intent 或包管理命令。类型名称由本仓确定，线协议归 ab-proto。
- [x] 按作用域和身份去重。仅在宿主核实唯一对应关系时附加增强动作，保留原生启动入口。未匹配、关联冲突或描述失效时仍保留可用的系统入口。继续支持只有 Recipe 的虚拟应用。普通条目不得自动进入助手上下文或获得执行权限。
- [x] 给 DE 与 Client 提供可独立运行的对照用例。包括本机与远端同名、两种安装来源同名、同一入口重复上报、名称随语言变化、同一应用多个启动入口、卸载后旧选择、远端断线。验收时检查不会因名称或列表下标变化改投其他目标。

首批测试使用模拟数据，独立检出无需 Android SDK 或 Linux 桌面。与 Recipe 负责人核对可选关联语义。交付可引用版本和最小调用示例，消费方各自决定平台适配与授权。

## 边界与后续拆分

| 位置 | 负责范围 |
|---|---|
| 现有 ab-core 库 | 目录、逻辑路由、条件、参数与组合校验、界面和上下文所需数据 |
| 本仓可选的执行与 Linux 适配 crate | 两个宿主实际需要复用的 Bridge 通信、执行或平台适配。先比较实现，按需求提取，保持独立依赖 |
| DE、Server 与 Client 的本机适配 | 各自获取可信状态、核验目标、权限与用户确认、安排执行、处理回执和失效 |
| Recipe 与 ab-proto | 分别维护应用描述规范与远程线协议，Core 不绑定传输报文 |

当前不要求新建仓库、空 crate 或常驻服务。纯核心库不引入 GTK、niri、Iroh、模型 SDK 或设备访问。第二轮验证组合应用在两宿主产生一致的参数、步骤、返回字段和验证条件，文件句柄由目标宿主核验。

## 验收与交接

- 对齐 Recipe 负责人交付的版本。在同级检出时由本仓负责人从 ab-recipe 目录运行 `python3 fixtures/build.py`，检查 [cases.json](../tests/cases.json) 差异。独立检出 Core 仍可运行夹具测试。
- 复用 [v2 测试](../tests/v2.rs) 与 [手动动作测试](../tests/manual.rs)。运行 `cargo fmt --check`、`cargo test --locked`、`cargo clippy --locked --all-targets -- -D warnings`。记录无模型、无网络、无桌面条件下的测试结果。
- 给 DE 和 Server 交付可引用的版本、最小调用示例、动作结果和错误语义。只改本仓，宿主负责人各自更新依赖。五仓工作区总计划位于 `ab-de/docs/integration.md`。

## 调用顺序

同级 Rust 宿主可使用 `ab-core = { path = "../ab-core" }`，嵌套 crate 相应调整相对路径。保留包版本 0.1.0，避免让现有 DE 锁文件失效。**本次工作树含未提交内容，单独引用基线提交无法取得这些 API**。下面的摘要用于交接比对。可用 `cargo package --allow-dirty --locked --offline` 生成本地源码包，解包后的目录也可用作路径依赖。发布后消费仓再锁定完整提交。离线运行 `cargo run --locked --offline --example shared` 只需本仓和已缓存的 Cargo 依赖。

### 从前台身份到动作

| 宿主的问题 | Core 接口 | 使用范围 |
|---|---|---|
| 这份描述声明了什么 | `Catalog::recipe`、`Recipe::declared_actions` | 本机检查，含私有和未绑定动作。`action` 提供完整 v2 声明 |
| 现在能提出哪些手动动作 | `available_actions(&state, Caller::Manual)`、`action_for` | 含无绑定动作。只显示已绑定操作时沿用 `manual_bindings` |
| 助手可以发现什么 | `Caller::Agent`、`context_for` | 仅显式公开的动作和对应参数约束。宿主进一步按任务和实例筛选 |
| 当前实例能否支持 | `requirements`、`form_for` | 宿主检查协议和方法、可读字段、程序、探针和比对能力。未知需求拒绝 |
| 可以准备什么 | `prepare_action`、`Catalog::plan` | 校验根动作、来源和实参，填充默认值。计划还展开子动作并逐个调用宿主策略 |
| 能否执行、在哪执行 | 目标宿主最终决定 | 复核用户、原节点、会话、实例、代次、状态版本、完整计划、资源与当前授权，逐步检查。任何发现或准备结果都不授予权限 |

`Catalog::scan` 只接受受信目录。重复 ID 全部停用，依赖缺失或越权公开的组合及依赖方也停用，原因见 `skipped`。单独 `Recipe::parse` 只检查单文件，不能代替跨文件校验。为兼容 DE，公开的 `definition` 和 `Catalog` 集合仍可访问，调用方须把已解析定义当作只读数据。新内容应重新解析、审批和建目录。不要直接把远端 JSON 当作可信模板、定义或证据。

1. 先确认目标唯一。终端传已核实的前台可执行文件基名给 `terminal`。GUI 与移动宿主核实原生入口。没有可靠匹配就清除旧动作和上下文，保留已授权的基础输入或原生启动。
2. `needed(id)` 只请求当前动作的条件和步骤状态实参，按提供者分组去重。宿主先剔除不属于原实例、过期或错误的采样，再调用 `project_state`。例如 `{"ab.bridge@1":{"mode":"normal","modified":true}}` 映射为逻辑字段。非法或缺失值被省略，不沿用旧样本。v1 沿用宿主提供的逻辑状态。
3. `ActionInfo` 可序列化，不含执行声明。模拟 Server 只支持 Vim 的两个模式动作，在普通模式下得到 `[{"id":"insert","label":"进入插入模式","parameters":{}}]`，插入模式只给出 `normal`。桌面普通模式已修改时还能手动保存，助手看不到 `save`。协议字段由 ab-proto 映射。不要传输完整描述、执行参数、键表或未筛选的安装清单。
4. `context_for(&state, keep)` 仅允许进一步收窄动作及对应参数。v2 状态须标记 `agent: true`，v1 保留原有 mode。当前规范的参数公开范围随动作，禁止把秘密写入说明、标签、默认值。只传任务需要的状态，发送前由宿主审查可外发字段。完整调用实参和资源句柄不进入上下文。
5. 手动表单调用 `form_for(&state, keep)`，返回可用动作、标签、按顺序排列的字段、类型约束与可选控件提示。不具备主控件时使用相同类型的基本控件。保留 `form()` 获取静态模板。Agent 不使用手动表单。
6. ID 查询与调用准备分开。旧 `resolve` 仍按绑定查找，按 ID 读取同一执行声明用 `resolve_action`。旧 `prepare(..., agent)` 仍限 v2，新增 `prepare_action` 也可校验 v1 的空对象。不把旧命令升级为通用执行器。改绑后语义不变，原有内容审批仍须更新。

### 原生入口与选择失效

`directory::AppDirectory` 只处理宿主筛选后的入口。下面是两条同名数据的字段示意，不定义线协议。真实标识由适配器按操作系统用户、安装渠道和具体启动入口给出。

| node | NativeEntry.source | id | name | icon | capabilities | recipe |
|---|---|---|---|---|---|---|
| desktop | linux.system | browser.desktop | 浏览器 | browser | launch | 无 |
| phone | android.personal | browser/Main | 浏览器 | 无 | launch | 无 |

- 调用 `replace_node(node, &catalog, entries, standalone)` 替换一个节点的完整快照，空目录可传 `&Catalog::default()`。从未配对也可只加载本机。每个节点使用自己的受信目录和获准公开的独立 Recipe 启动 ID 列表，例如 `["archive"]`，仅有 launch 的定义可以作为独立入口。未开放的应用不会被自动补回。
- `EntryKey` 由节点、`Origin::Native(source)` 或 `Origin::Recipe`、入口 ID 组成。相同键最后一次的名称和图标生效，能力取交集，关联不一致时停用增强。不同来源、节点或启动 ID 一律保留。展示顺序由宿主选择。
- 宿主核实唯一对应关系后才传 `recipe: Some(RecipeLink::from(recipe))`。检查来源、稳定身份及审批记录，不能按名称、图标或进程提示推断。Core 要求受信目录中 ID 唯一、摘要相同、类型为 GUI/TUI/CLI。关联成功时保留原生启动，去掉相同的独立 Recipe 入口。关联失效或冲突时 `AppEntry::recipe` 返回空，原生入口仍可用。虚拟应用、设备和服务不能冒充原生增强。
- 展示时保存 `select(key)` 返回的 `Selection`，确认前以 `resolve(&selection)` 重新查询，并由宿主复核真实启动对象。完整刷新会撤销该节点所有旧选择，改名后稳定键仍可用于恢复高亮。无效入口数据会让整批更新失败并清空该节点，适配器应先清洗无效行。断线调用 `disconnect(node)`。重连、重装、切换目录或刷新后，旧选择不可用于执行。选择仅限进程内，跨端引用和防重放由宿主与协议层负责。

### 组合计划和结果

`Catalog::plan` 返回 `PreparedPlan { args, template, .. }`。能力回调覆盖根及所有子动作，包括组合自身。宿主对每层检查 `requirements`，不支持 `SameBytes` 就拒绝完整备份计划。状态条件仅在根准备时检查，子动作在实际执行前用各自新状态和 `prepare_action` 复核。`matches_catalog` 比较全部依赖的源摘要，同修订换内容也要重新审批。授权应绑定原请求及规范化实参，不能依靠这个布尔值。

[双宿主测试](../tests/hosts.rs)使用相同的 archive 1 → ffmpeg 2 → copy 2。首步输入是视频句柄和 standard 画质。压缩结果先验证首视频流 h264 且包数为正，再向接收者签发 file 视图。副本须通过非空探针和逐字节比对。只有两个结果均验证成功，才投影 compressed 和 backup_file。

- `capability::step_args` 保留演练语义。实际文件视图使用 `step_args_with`，回调核对同一请求、原签发者、设备、会话、来源和接收实例、文件身份、访问范围，返回新句柄。不能直接使用路径，也不能跨节点复用句柄。相同类型的资源同样由宿主逐次检查。
- `verify_result` 接收叶子模板、原参数、单次 `Evidence` 与输出。支持可信业务回执、字段与常量或参数比较、结构化 JSON 探针和宿主提供的字节比对结果。宿主须保证采样新鲜、来源可信、未超时，解析探针时拒绝重复键。Core 不运行程序、不读文件、不启动计时器。只有交付回执或缺少验证声明时，不可报告验证成功。
- 仅把已验证输出按顺序传给后续步骤及 `sequence_outputs`。后者按显式 from 或末步同名映射返回，检查数量、字段、类型。普通 JSON 无法证明来源，宿主必须保管请求内的证据和顺序。取消、失败、超时或结果未知时停止，保留已交付步骤，不自动重试或假定已回滚。

### 失败语义与回退

| 结果 | 宿主处理 |
|---|---|
| `Option::None` 或候选为空 | 缺定义、身份不唯一、条件不满足、来源受限或选择失效。收起相关动作，保留原生启动或普通输入 |
| `Err(String)` | 导入、准备或计划检查失败时停止该路径。文本用于本地诊断，不作为稳定协议错误码 |
| 验证失败或证据缺失 | 不推进后续步骤，区分未交付、已交付和结果未知。重新获取状态，由用户决定下一步 |
| Bridge 缺失、版本冲突或断线 | 不加载未经审批的组件，不猜模式，不投递到其他目标。手动终端仍可用 |

### 复用评估

检查了 DE 的 `src/terminal.rs`、`src/capability.rs`、`session/capabilities.py`、`session/process.py` 和 Server 的 `crates/abd/src/{session,linux_session}.rs`。DE 通过前台、会话和 Bridge 连接核验目标，受管进程使用暂存、探针和发布。Server 负责持久 PTY、回放、Linux 会话隔离及子进程回收。当前可共享的是状态投影、需求判断、计划、返回映射和验证条件。没有两个可直接共用的 Bridge 连接、进程调度或任务管理实现。保留单库。待双方确定相同的握手、取消或进程适配契约后再分包。Core 不接触窗口、文件授权、包管理器、模型或网络。

## 本轮验收记录

| 项目 | 记录 |
|---|---|
| 工作树 | Core 基线 `ef9aa33`，Recipe 基线 `4b5d026`，DE 基线 `fc69af4`，Server 基线 `2f4a28d`。各自含未提交内容。Core 保留已有手动绑定、命名步骤、文件视图、same_bytes 和夹具改动 |
| Core 源码快照 | `shasum -a 256 Cargo.toml Cargo.lock src/*.rs \| shasum -a 256` 得到 `cf2f6a24e6b03926e1c8735799baa6926e40f6ecfa8c62ee525b511dc619df01` |
| 固定输入 | Recipe 0.3 草案，Vim revision 4，org.ab.vim 1.0.2，ab.bridge@1。Vim 原文 SHA-256 为 `355c5f8bd6e470f63c8dd698d67ff4a16a85b4de8c009fb464211a6e0015784a`，与开发起点的 DE 50-vim.abr 一致 |
| 并行变更 | DE 的 50-vim.abr 后续变为 revision 5 和 org.ab.vim 1.0.3，SHA-256 为 `47dc4607df9b0cd7a8f9d8ae4a1b0e93fba3b94620144de8558c8094644a1ee4`。与 Recipe 仅差两处版本字段。双宿主测试按该差异派生实例并核对摘要，两个版本的动作和上下文相同，旧计划失效。正式联调前须选定同一修订并单独审批组件 |
| 早期共享夹具 | 在 Recipe 目录运行 `python3 -B fixtures/build.py`，只写入 Core。9 份来源、旧版组合及 59 个反例。刷新前后 tests/cases.json 摘要均为 `4a34a569bf44632f8d7224d8dd7867a3cb04263757cae2414575cc56445c545e` |
| 环境和测试 | macOS ARM64，rustc 1.95.0。Core 19 个测试、格式检查、Clippy 零警告、Rustdoc 和 shared 示例通过。使用 DE 现有锁文件、构建产物定向到 Core 的 target/de-compat，DE 11 个 Rust 测试通过 |
| 性能 | Release 运行 measure，使用 DE 的 9 份描述。最终 21 次独立进程中位数为导入 1.135 ms、100 万次绑定解析 29.15 ms、100 万次按 ID 查询 58.08 ms、合并 1000 个模拟入口 0.421 ms。普通模式上下文 202 字节。初始工作树 5 次绑定解析中位数 35.91 ms。各轮负载不同，另有 5 次测得约 50 ms，不能据此判定提速。未计状态采集、执行、界面和网络 |
| 范围 | Linux、Android 与双宿主场景为模拟，组合使用合成探针和句柄。未接设备、真实 Bridge、PTY、媒体进程、远端协议或实际文件系统授权，未部署 |

## 五仓联调补充

[兼容测试](../tests/compat.rs) 直接读取 Recipe 导出的 10 份来源、旧版组合和 59 个反例所在的 cases.json。三组矩阵分别验证 Vim 两版摘要、绑定与手动及助手可见性，原生浏览器的精确关联和冲突回退，以及组合步骤的探针证据与输出。运行 `python3 -B ../ab-recipe/fixtures/build.py --check` 可只读比对导出结果。独立检出 Core 可直接运行 `cargo test --locked`。

本轮 DE 与 Server 采用 Vim revision 5、org.ab.vim 1.0.3。revision 4 保留用于兼容验证。Server 正式依赖仍固定在 Core `ef9aa33`，使用当前 Core 工作树替换依赖的隔离副本也已通过 Linux x86_64 的 abd 测试目标交叉编译检查。各宿主可分步迁移，停用增强时沿用现有手动输入、系统启动及旧终端路径。
