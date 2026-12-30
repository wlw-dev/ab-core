//! AB Recipe 的启动目录与输入路由。只产生数据，不执行进程、不采集输入。
pub mod capability;
pub mod directory;
mod discovery;
pub use discovery::{ActionInfo, Caller, PreparedPlan, Requirement};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Launch {
    pub title: String,
    pub requires: Vec<String>,
    pub argv: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct Header {
    version: u32,
    id: String,
    kind: String,
    #[serde(rename = "match")]
    matches: Vec<String>,
    launch: Option<Launch>,
    actions: BTreeMap<String, Action>,
    bindings: Vec<Binding>,
}

#[derive(Debug, Deserialize)]
struct Action {
    label: String,
    when: BTreeMap<String, Value>,
    run: Value,
    #[serde(skip)]
    state_args: BTreeSet<String>,
    #[serde(default)]
    agent: bool,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Binding {
    trigger: Trigger,
    action: String,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "kind", deny_unknown_fields)]
enum Trigger {
    #[serde(rename = "press")]
    Press {
        key: String,
        #[serde(default)]
        layer: Option<String>,
    },
    #[serde(rename = "radial")]
    Radial { slot: String },
}

#[derive(Debug)]
pub struct Recipe {
    pub source_digest: String,
    pub definition: Option<Value>,
    pub id: String,
    pub kind: String,
    pub matches: Vec<String>,
    pub launch: Option<Launch>,
    actions: BTreeMap<String, Action>,
    bindings: BTreeMap<String, String>,
    manual: String,
}

fn valid(s: &str) -> bool {
    !s.trim().is_empty() && !s.chars().any(char::is_control)
}
fn ident(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 128
        && !s.starts_with(['.', '-'])
        && s.bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
}

fn enabled(a: &Action, state: &Value) -> bool {
    a.when.iter().all(|(k, v)| state.get(k) == Some(v))
}

fn parse_header(yaml: &str) -> Result<Value, String> {
    // serde_yaml_ng 在构造值前展开锚点、消去标准标签。把这两种指示符换成
    // 无定义的别名做语法预检，由同一个解析器处理引号、字面量和注释。
    // 预检不构造值，实际解析和摘要始终使用原文。
    if yaml.contains(['&', '!']) {
        let probe = yaml.replace(['&', '!'], "*");
        serde_yaml_ng::from_str::<serde::de::IgnoredAny>(&probe)
            .map_err(|_| "不支持 YAML 锚点、别名或标签")?;
    }
    fn json_compatible(value: &serde_yaml_ng::Value) -> bool {
        use serde_yaml_ng::Value as Yaml;
        match value {
            Yaml::Mapping(m) => m.iter().all(|(k, v)| k.is_string() && json_compatible(v)),
            Yaml::Sequence(items) => items.iter().all(json_compatible),
            Yaml::Tagged(_) => false,
            Yaml::Number(n) => n.as_f64().is_some_and(f64::is_finite),
            _ => true,
        }
    }
    let raw: serde_yaml_ng::Value = serde_yaml_ng::from_str(yaml).map_err(|e| e.to_string())?;
    if !json_compatible(&raw) {
        return Err("文件头仅允许 JSON 兼容值和字符串键".into());
    }
    serde_json::to_value(raw).map_err(|e| e.to_string())
}

impl Recipe {
    pub fn read(path: &Path) -> Result<Self, String> {
        if path.extension().is_none_or(|ext| ext != "abr") {
            return Err("仅支持 .abr 文件".into());
        }
        let mut text = String::new();
        fs::File::open(path)
            .and_then(|f| f.take(65537).read_to_string(&mut text))
            .map_err(|e| e.to_string())?;
        Self::parse(&text)
    }

    pub fn parse(text: &str) -> Result<Self, String> {
        if text.len() > 65536 {
            return Err("超过 64 KiB".into());
        }
        use sha2::{Digest, Sha256};
        let source_digest = format!("{:x}", Sha256::digest(text.as_bytes()));
        let text = text.replace("\r\n", "\n");
        let (yaml, manual) = text
            .strip_prefix("---\n")
            .and_then(|s| s.split_once("\n---\n"))
            .ok_or("文件头不完整")?;
        let mut data = parse_header(yaml)?;
        let definition = if data["version"] == 2 {
            capability::validate(&mut data)?;
            let original = data.clone();
            data["kind"] = data
                .get("interface")
                .cloned()
                .unwrap_or_else(|| data["kind"].clone());
            if data.get("match").is_none() {
                data["match"] = serde_json::json!([]);
            }
            if data["kind"] == "virtual" && data["launch"].is_object() {
                data["launch"]["argv"] = serde_json::json!([]);
            }
            Some(original)
        } else {
            None
        };
        let mut h: Header = serde_json::from_value(data).map_err(|e| e.to_string())?;
        let virtual_app = h.kind == "virtual" && definition.is_some();
        let passive =
            definition.is_some() && matches!(h.kind.as_str(), "service" | "device" | "virtual");
        if !matches!(h.version, 1 | 2)
            || !ident(&h.id)
            || (!passive
                && (!matches!(h.kind.as_str(), "tui" | "cli" | "gui") || h.matches.is_empty()))
            || !h.matches.iter().all(|s| valid(s))
        {
            return Err("身份或版本无效".into());
        }
        if let Some(l) = &h.launch
            && (!valid(&l.title)
                || !l.requires.iter().all(|s| ident(s))
                || (!virtual_app && !l.argv.first().is_some_and(|cmd| l.requires.contains(cmd)))
                || !l.argv.iter().all(|s| valid(s)))
        {
            return Err("无效启动参数或命令未声明".into());
        }
        for (name, a) in &mut h.actions {
            if definition.is_some()
                && let Some(steps) = a.run["steps"].as_array()
            {
                for step in steps {
                    for x in step["args"].as_object().unwrap().values() {
                        if let Some(k) = x["state"].as_str() {
                            a.state_args.insert(k.into());
                        }
                    }
                }
            }
            if !ident(name)
                || !valid(&a.label)
                || (definition.is_none()
                    && !a.when.values().all(|v| v.is_boolean() || v.is_string()))
                || a.run.get("type").and_then(Value::as_str).is_none()
            {
                return Err("动作无效".into());
            }
        }
        let mut bindings = BTreeMap::new();
        for b in h.bindings {
            let key = match b.trigger {
                Trigger::Press { key, layer }
                    if matches!(
                        key.as_str(),
                        "A" | "B" | "X" | "Y" | "UP" | "DOWN" | "LEFT" | "RIGHT" | "L3" | "R3"
                    ) =>
                {
                    match layer.as_deref() {
                        None | Some("base") => key,
                        Some("fn") => format!("fn:{key}"),
                        _ => return Err("不支持的层".into()),
                    }
                }
                Trigger::Radial { slot }
                    if matches!(
                        slot.as_str(),
                        "N" | "NE" | "E" | "SE" | "S" | "SW" | "W" | "NW"
                    ) =>
                {
                    format!("radial:{slot}")
                }
                _ => return Err("无效或保留输入".into()),
            };
            if !h.actions.contains_key(&b.action) || bindings.insert(key, b.action).is_some() {
                return Err("重复绑定或未知动作".into());
            }
        }
        Ok(Self {
            source_digest,
            definition,
            id: h.id,
            kind: h.kind,
            matches: h.matches,
            launch: h.launch,
            actions: h.actions,
            bindings,
            manual: manual.trim().into(),
        })
    }

    /// key 是应用层触发器，例如 A、fn:A 或 radial:N。无绑定时不回退。
    pub fn resolve(&self, key: &str, state: &Value) -> Option<&Value> {
        self.resolve_action(self.bound(key)?, state, Caller::Manual)
    }

    /// 宿主本地按 ID 取得执行声明。不会校验参数、授权或执行，禁止发给菜单或模型。
    pub fn resolve_action(&self, id: &str, state: &Value, caller: Caller) -> Option<&Value> {
        let a = self.actions.get(id)?;
        self.visible(a, state, caller).then_some(&a.run)
    }

    /// 供宿主按需展示当前可用的手动操作，键表和未公开动作不进入助手上下文。
    pub fn manual_bindings<'a>(
        &'a self,
        state: &'a Value,
    ) -> impl Iterator<Item = (&'a str, &'a str, &'a str)> {
        self.bindings.iter().filter_map(move |(binding, name)| {
            let action = self.actions.get(name)?;
            self.visible(action, state, Caller::Manual).then_some((
                binding.as_str(),
                name.as_str(),
                action.label.as_str(),
            ))
        })
    }

    /// 只构造模型可见的部分。输入与执行载荷留在本机。
    pub fn context(&self, state: &Value) -> Value {
        self.context_for(state, |_| true)
    }
}

#[derive(Debug, Default)]
pub struct Catalog {
    pub apps: Vec<Recipe>,
    /// 仅用于匹配前台应用，不改变启动器索引。
    pub descriptions: Vec<Recipe>,
    pub skipped: Vec<(PathBuf, String)>,
}

impl Catalog {
    /// 宿主已核实的可执行文件基名。只在唯一匹配时启用，不能退回容器动作。
    pub fn terminal(&self, executable: &str) -> Option<&Recipe> {
        let mut candidates = self.apps.iter().chain(&self.descriptions).filter(|app| {
            matches!(app.kind.as_str(), "tui" | "cli")
                && app.matches.iter().any(|name| name == executable)
        });
        let app = candidates.next()?;
        candidates.next().is_none().then_some(app)
    }

    /// 单层、稳定排序。只读取普通文件。冲突的 ID 全部停用，防止按枚举顺序替换。
    pub fn scan(dir: &Path) -> io::Result<Self> {
        let mut result = Self::default();
        let mut files = Vec::new();
        for entry in fs::read_dir(dir)? {
            let entry = entry?;
            let p = entry.path();
            if entry.file_type()?.is_file()
                && p.extension().is_some_and(|e| e == "abr")
                && !entry.file_name().to_string_lossy().starts_with('.')
            {
                files.push(p)
            }
        }
        files.sort();
        let mut seen = BTreeSet::new();
        let mut duplicates = BTreeSet::new();
        let mut entries = Vec::new();
        for path in files {
            match Recipe::read(&path) {
                Ok(app) => {
                    if !seen.insert(app.id.clone()) {
                        duplicates.insert(app.id.clone());
                    }
                    entries.push((path, app));
                }
                Err(e) => result.skipped.push((path, e)),
            }
        }
        let mut invalid = capability::invalid(&entries, &duplicates);
        for (path, app) in entries {
            if duplicates.contains(&app.id) {
                result.skipped.push((path, "应用 ID 重复".into()))
            } else if let Some(why) = invalid.remove(&app.id) {
                result.skipped.push((path, why));
            } else if app.launch.is_none() {
                result.descriptions.push(app)
            } else {
                result.apps.push(app)
            }
        }
        Ok(result)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Route {
    Launcher,
    Left,
    Right,
    Layer,
    CloseWindow,
    Agent,
    Dictate,
    Application,
    Unassigned,
}

/// 按下时分流；宿主锁定语音路径直到松开 RT。
pub fn route(key: &str, layer: bool) -> Route {
    match key {
        "MENU" => Route::Launcher,
        "LB" => Route::Left,
        "RB" => Route::Right,
        "LT" => Route::Layer,
        "B" if layer => Route::CloseWindow,
        "RT" if layer => Route::Dictate,
        "RT" => Route::Agent,
        "A" | "B" | "X" | "Y" | "UP" | "DOWN" | "LEFT" | "RIGHT" | "L3" | "R3" => {
            Route::Application
        }
        _ => Route::Unassigned,
    }
}
