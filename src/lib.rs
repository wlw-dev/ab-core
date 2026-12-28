//! AB Recipe 的启动目录与输入路由。只产生数据，不执行进程、不采集输入。
pub mod capability;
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
        let raw: serde_yaml_ng::Value = serde_yaml_ng::from_str(yaml).map_err(|e| e.to_string())?;
        let mut data = serde_json::to_value(raw).map_err(|e| e.to_string())?;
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
        let h: Header = serde_json::from_value(data).map_err(|e| e.to_string())?;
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
        for (name, a) in &h.actions {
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
        let a = self.actions.get(self.bindings.get(key)?)?;
        enabled(a, state).then_some(&a.run)
    }

    /// 只构造模型可见的部分。输入与执行载荷留在本机。
    pub fn context(&self, state: &Value) -> Value {
        let actions: BTreeMap<_, _> = self
            .actions
            .iter()
            .filter(|(_, a)| a.agent && enabled(a, state))
            .map(|(k, a)| (k, &a.label))
            .collect();
        let mut visible = serde_json::json!({});
        if let Some(d) = &self.definition {
            for (k, t) in d["state"].as_object().unwrap() {
                if t["agent"] == true && capability::accepts(t, &state[k]) {
                    visible[k] = state[k].clone();
                }
            }
            let mut parameters = serde_json::json!({});
            for k in actions.keys() {
                let spec = &d["actions"][k]["parameters"];
                if spec.as_object().is_some_and(|o| !o.is_empty()) {
                    parameters[k] = spec.clone();
                }
            }
            return serde_json::json!({"app":self.id,"summary":d["summary"],"manual":self.manual,
                "state":visible,"actions":actions,"parameters":parameters});
        }
        if let Some(mode) = state.get("mode").and_then(Value::as_str) {
            visible["mode"] = mode.into()
        }
        serde_json::json!({"app":self.id,"manual":self.manual,"state":visible,"actions":actions})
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
        let mut candidates =
            self.apps.iter().chain(&self.descriptions).filter(|app| {
                app.kind != "gui" && app.matches.iter().any(|name| name == executable)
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
        "RT" if layer => Route::Dictate,
        "RT" => Route::Agent,
        "A" | "B" | "X" | "Y" | "UP" | "DOWN" | "LEFT" | "RIGHT" | "L3" | "R3" => {
            Route::Application
        }
        _ => Route::Unassigned,
    }
}
