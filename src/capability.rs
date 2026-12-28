//! v2 导入、引用检查和纯计划。运行时实例与权限只由宿主绑定。
#[path = "argv.rs"]
mod argv;
use super::{Catalog, Manuscript, ident, valid};
use serde_json::{Map, Value as V, json};
use std::collections::BTreeMap;
type Result<T> = std::result::Result<T, String>;
fn check(ok: bool, why: &str) -> Result<()> {
    if ok { Ok(()) } else { Err(why.into()) }
}
fn obj(v: &V) -> Result<&Map<String, V>> {
    v.as_object().ok_or_else(|| "应为对象".into())
}
fn shape(v: &V, keys: &str) -> Result<()> {
    check(
        obj(v)?
            .keys()
            .all(|k| keys.split_whitespace().any(|s| s == k)),
        "未知字段",
    )
}
fn id(v: &V) -> Result<&str> {
    v.as_str()
        .filter(|s| ident(s))
        .ok_or_else(|| "标识无效".into())
}
fn protocol(v: &V) -> bool {
    v.as_str()
        .and_then(|s| s.split_once('@'))
        .is_some_and(|(n, r)| {
            ident(n) && r.parse::<u32>().is_ok_and(|v| v > 0 && v.to_string() == r)
        })
}
fn revision(v: &V) -> bool {
    v.as_u64().is_some_and(|r| r > 0 && r <= u32::MAX as u64)
}
fn flag(v: &V, k: &str) -> bool {
    v.get(k).is_none_or(V::is_boolean)
}
fn def(v: &mut V, k: &str, val: V) {
    v.as_object_mut().unwrap().entry(k).or_insert(val);
}
fn option(v: &V) -> &V {
    v.get("id").unwrap_or(v)
}
fn range(t: &V) -> (i64, i64) {
    (
        t["min"].as_i64().unwrap_or(i64::MIN),
        t["max"].as_i64().unwrap_or(i64::MAX),
    )
}
/// 资源必须是宿主签发的间接句柄。这里只检查形状，不能授予访问权。
pub fn accepts(t: &V, v: &V) -> bool {
    match t["type"].as_str() {
        Some("integer") => v.as_i64().is_some_and(|i| {
            let (a, b) = range(t);
            (a..=b).contains(&i)
        }),
        Some("boolean") => v.is_boolean(),
        Some("string") => v.as_str().is_some_and(|s| valid(s) && s.len() <= 4096),
        Some("enum") => {
            v.is_string()
                && t["values"]
                    .as_array()
                    .is_some_and(|a| a.iter().any(|x| option(x) == v))
        }
        Some("resource") => {
            v.as_object().is_some_and(|m| m.len() == 2)
                && v["resource"] == t["resource"]
                && id(&v["handle"]).is_ok()
        }
        _ => false,
    }
}
fn spec(t: &V, role: &str) -> Result<()> {
    let extra = match role {
        "state" => "provider field agent",
        "param" => "default required",
        _ => "",
    };
    let attrs = match t["type"].as_str() {
        Some("integer") => {
            check(
                ["min", "max"]
                    .iter()
                    .all(|k| t.get(k).is_none_or(V::is_i64))
                    && range(t).0 <= range(t).1,
                "整数范围无效",
            )?;
            "min max"
        }
        Some("enum") => {
            let vals = t["values"].as_array().ok_or("枚举缺少选项")?;
            check(
                !vals.is_empty()
                    && vals.iter().enumerate().all(|(i, x)| {
                        (x.as_str().is_some_and(valid)
                            || (shape(x, "id label").is_ok()
                                && id(&x["id"]).is_ok()
                                && x["label"].as_str().is_some_and(valid)))
                            && !vals[..i].iter().any(|y| option(y) == option(x))
                    }),
                "枚举无效",
            )?;
            "values"
        }
        Some("resource") if role != "state" => {
            id(&t["resource"])?;
            "resource"
        }
        Some("string" | "boolean") => "",
        _ => return Err("未知类型".into()),
    };
    shape(t, &format!("type label {attrs} {extra}"))?;
    check(
        t.get("label").is_none_or(|x| x.as_str().is_some_and(valid)) && flag(t, "agent"),
        "类型标签无效",
    )?;
    if let Some(required) = t.get("required") {
        check(
            required.as_bool() == Some(t.get("default").is_none()),
            "必填与默认值冲突",
        )?;
    }
    if role == "state" {
        check(
            protocol(&t["provider"]) && id(&t["field"]).is_ok(),
            "状态提供者无效",
        )?;
    }
    check(
        t.get("default")
            .is_none_or(|v| t["type"] != "resource" && accepts(t, v)),
        "默认值无效",
    )
}
fn compatible(src: &V, dst: &V) -> bool {
    src["type"] == dst["type"]
        && match src["type"].as_str() {
            Some("integer") => range(src).0 >= range(dst).0 && range(src).1 <= range(dst).1,
            Some("resource") => src["resource"] == dst["resource"],
            Some("enum") => src["values"]
                .as_array()
                .is_some_and(|a| a.iter().all(|v| accepts(dst, option(v)))),
            Some("boolean" | "string") => true,
            _ => false,
        }
}
fn reference(x: &V, t: &V, p: &V, state: &V, prior: &[V]) -> bool {
    if let Some(r) = x.as_object() {
        let source = if let Some(k) = x["param"].as_str().filter(|_| r.len() == 1) {
            &p[k]
        } else if let Some(k) = x["state"].as_str().filter(|_| r.len() == 1) {
            &state[k]
        } else if let (Some(i), Some(k), 2) = (x["step"].as_u64(), x["field"].as_str(), r.len()) {
            let Some(step) = prior.get(i as usize) else {
                return false;
            };
            &step[k]
        } else {
            return false;
        };
        return compatible(source, t);
    }
    accepts(t, x)
}

pub(super) fn validate(d: &mut V) -> Result<()> {
    shape(
        d,
        "version id revision kind interface match launch summary reference state actions bindings ui bridges",
    )?;
    id(&d["id"])?;
    check(
        revision(&d["revision"]) && d["bindings"].is_array(),
        "缺少修订或绑定",
    )?;
    if let Some(bridges) = d.get("bridges") {
        let list = bridges.as_array().ok_or("桥接依赖无效")?;
        let mut seen = std::collections::BTreeSet::new();
        check(list.len() <= 8, "桥接依赖过多")?;
        for b in list {
            shape(b, "id version protocol capabilities")?;
            let mut caps = std::collections::BTreeSet::new();
            let v = b["version"].as_str().ok_or("缺少桥接版本")?;
            check(
                seen.insert(id(&b["id"])?)
                    && b["protocol"] == "ab.bridge@1"
                    && v.split('.').count() == 3
                    && v.split('.')
                        .all(|n| n.parse::<u16>().is_ok_and(|x| x.to_string() == n))
                    && b["capabilities"].as_array().is_some_and(|a| {
                        (1..=32).contains(&a.len())
                            && a.iter().all(|x| id(x).is_ok_and(|n| caps.insert(n)))
                    }),
                "桥接声明无效",
            )?;
        }
    }
    for k in ["summary", "reference"] {
        check(
            d.get(k).is_none_or(|x| x.as_str().is_some_and(valid)),
            "说明无效",
        )?;
    }
    match d["kind"].as_str() {
        Some("application") => match d["interface"].as_str() {
            Some("virtual") => {
                check(d.get("match").is_none(), "虚拟应用不能声明进程")?;
                if let Some(l) = d.get_mut("launch") {
                    shape(l, "title requires")?;
                    check(
                        l["title"].as_str().is_some_and(valid)
                            && l["requires"]
                                .as_array()
                                .is_some_and(|a| a.iter().all(|v| id(v).is_ok())),
                        "虚拟入口无效",
                    )?;
                }
            }
            Some("cli" | "tui" | "gui") => check(
                d["match"].as_array().is_some_and(|a| {
                    !a.is_empty() && a.iter().all(|v| v.as_str().is_some_and(valid))
                }),
                "缺少身份",
            )?,
            _ => return Err("界面类型无效".into()),
        },
        Some("device" | "service") => check(
            ["match", "interface", "launch"]
                .iter()
                .all(|k| d.get(k).is_none()),
            "服务与设备不能伪装应用",
        )?,
        _ => return Err("种类无效".into()),
    }
    def(d, "state", json!({}));
    for (k, t) in obj(&d["state"])? {
        check(ident(k), "状态名无效")?;
        spec(t, "state")?;
    }
    let state = d["state"].clone();
    for (n, a) in d["actions"].as_object_mut().ok_or("缺少动作")? {
        shape(
            a,
            "label implements when agent composable parameters returns run verify",
        )?;
        check(
            ident(n)
                && !n.starts_with("user.")
                && a["label"].as_str().is_some_and(valid)
                && flag(a, "agent")
                && flag(a, "composable")
                && a.get("implements").is_none_or(|v| id(v).is_ok()),
            "动作字段无效",
        )?;
        for k in ["parameters", "returns", "when"] {
            def(a, k, json!({}));
        }
        for (k, v) in obj(&a["when"])? {
            check(accepts(&state[k], v), "条件类型或状态无效")?;
        }
        for (key, role) in [("parameters", "param"), ("returns", "return")] {
            for (k, t) in obj(&a[key])? {
                check(ident(k), "字段名无效")?;
                spec(t, role)?;
            }
        }
        let run = &a["run"];
        match run["type"].as_str() {
            Some("call") if run["executor"] == "process.argv@1" => {
                argv::validate(a)?;
                continue;
            }
            Some("call") => {
                match (run["executor"].as_str(), run["method"].as_str()) {
                    (Some("ab.bridge@1" | "wayland@1"), Some("input.key")) => {
                        shape(run, "type executor method key")?;
                        id(&run["key"])?;
                    }
                    (Some("ab.bridge@1" | "wayland@1"), Some("terminal.exec")) => {
                        shape(run, "type executor method program")?;
                        id(&run["program"])?;
                    }
                    _ => shape(run, "type executor method")?,
                }
                check(
                    protocol(&run["executor"]) && id(&run["method"]).is_ok(),
                    "执行器无效",
                )?;
            }
            Some("sequence") => {
                shape(run, "type steps")?;
                check(
                    run["steps"]
                        .as_array()
                        .is_some_and(|s| (1..=16).contains(&s.len()))
                        && a.get("verify").is_none(),
                    "组合步骤或返回声明无效",
                )?;
                for step in run["steps"].as_array().unwrap() {
                    shape(step, "target revision action args")?;
                    id(&step["target"])?;
                    id(&step["action"])?;
                    check(
                        revision(&step["revision"]) && step["args"].is_object(),
                        "步骤无效",
                    )?;
                }
            }
            _ => return Err("不支持的执行类型".into()),
        }
        if let Some(v) = a.get("verify") {
            check(
                v["timeout_ms"]
                    .as_u64()
                    .is_some_and(|x| (1..=30000).contains(&x)),
                "验证期限无效",
            )?;
            if v["receipt"] == true {
                shape(v, "timeout_ms receipt")?;
            } else {
                shape(v, "timeout_ms field equals")?;
                let field = id(&v["field"])?;
                check(
                    reference(&v["equals"], &state[field], &a["parameters"], &V::Null, &[]),
                    "验证期望无效",
                )?;
            }
        }
    }
    if let Some(ui) = d.get("ui") {
        shape(ui, "type primary fields")?;
        let primary = id(&ui["primary"])?;
        check(
            ui["type"] == "form" && d["actions"].get(primary).is_some(),
            "主动作无效",
        )?;
        let mut seen = std::collections::BTreeSet::new();
        if let Some(fields) = ui.get("fields") {
            for f in fields.as_array().ok_or("字段顺序无效")? {
                shape(f, "parameter presentation")?;
                let key = id(&f["parameter"])?;
                let t = &d["actions"][primary]["parameters"][key];
                check(seen.insert(key) && t.is_object(), "重复或悬空的字段")?;
                if let Some(hint) = f.get("presentation") {
                    check(
                        matches!(
                            (t["type"].as_str(), hint.as_str()),
                            (Some("boolean"), Some("switch"))
                                | (Some("string"), Some("text"))
                                | (Some("enum"), Some("segmented" | "select"))
                                | (Some("integer"), Some("number"))
                                | (Some("resource"), Some("picker"))
                        ) || (t["type"] == "integer"
                            && hint == "slider"
                            && t["min"].is_i64()
                            && t["max"].is_i64())
                            || (hint == "media_picker"
                                && matches!(t["resource"].as_str(), Some("image" | "video"))),
                        "控件与参数不相容",
                    )?;
                }
            }
        }
    }
    Ok(())
}

/// 对宿主已经解析的值进行严格类型校验和默认值填充。
pub fn normalize(specs: &V, args: &V) -> Result<V> {
    let mut supplied = obj(args)?.clone();
    let mut out = json!({});
    for (k, t) in obj(specs)? {
        let v = supplied
            .remove(k)
            .or_else(|| t.get("default").cloned())
            .ok_or_else(|| format!("缺少参数 {k}"))?;
        check(accepts(t, &v), "参数类型或范围错误")?;
        out[k] = v;
    }
    check(supplied.is_empty(), "未知参数")?;
    Ok(out)
}

impl Manuscript {
    pub fn action(&self, name: &str) -> Option<&V> {
        self.definition.as_ref()?["actions"].get(name)
    }
    pub fn bound(&self, key: &str) -> Option<&str> {
        self.bindings.get(key).map(String::as_str)
    }
    pub fn needed(&self, name: &str) -> BTreeMap<String, Vec<String>> {
        let mut groups = BTreeMap::<String, Vec<String>>::new();
        if let Some(d) = &self.definition
            && let Some(a) = self.actions.get(name)
        {
            for k in a.when.keys() {
                let field = &d["state"][k];
                groups
                    .entry(field["provider"].as_str().unwrap().into())
                    .or_default()
                    .push(field["field"].as_str().unwrap().into());
            }
        }
        groups
    }
    pub fn prepare(&self, name: &str, args: &V, state: &V, agent: bool) -> Result<V> {
        let a = self.action(name).ok_or("未知动作")?;
        check(!agent || a["agent"] == true, "私有动作")?;
        check(
            super::enabled(&self.actions[name], state),
            "状态未知或条件不满足",
        )?;
        normalize(&a["parameters"], args)
    }
}

type Index<'a> = BTreeMap<&'a str, &'a Manuscript>;
fn expand(
    index: &Index<'_>,
    app: &str,
    name: &str,
    agent: bool,
    path: &mut Vec<(String, String)>,
    budget: &mut usize,
) -> Result<V> {
    let node = (app.to_owned(), name.to_owned());
    check(
        path.len() < 8 && *budget > 0 && !path.contains(&node),
        "循环引用或计划过大",
    )?;
    *budget -= 1;
    let d = index
        .get(app)
        .and_then(|m| m.definition.as_ref())
        .ok_or("缺少定义")?;
    let a = d["actions"].get(name).ok_or("引用动作不存在")?;
    check(path.is_empty() || a["composable"] == true, "动作未开放组合")?;
    check(!agent || a["agent"] == true, "组合包含私有动作")?;
    path.push(node);
    let mut children = Vec::new();
    let mut prior = Vec::new();
    if let Some(steps) = a["run"]["steps"].as_array() {
        for step in steps {
            let child = expand(
                index,
                id(&step["target"])?,
                id(&step["action"])?,
                agent,
                path,
                budget,
            )?;
            check(child["revision"] == step["revision"], "引用修订不符")?;
            let params = &child["spec"]["parameters"];
            let args = &step["args"];
            for (k, t) in obj(params)? {
                check(
                    if let Some(x) = args.get(k) {
                        reference(x, t, &a["parameters"], &d["state"], &prior)
                    } else {
                        t.get("default").is_some()
                    },
                    "步骤参数不兼容",
                )?;
            }
            check(
                obj(args)?.keys().all(|k| params.get(k).is_some()),
                "多余步骤参数",
            )?;
            prior.push(child["spec"]["returns"].clone());
            children.push(child);
        }
    }
    if let Some(last) = prior.last() {
        for (k, t) in obj(&a["returns"])? {
            check(compatible(&last[k], t), "组合返回类型不匹配")?;
        }
    }
    path.pop();
    Ok(
        json!({"id":app,"revision":d["revision"],"state":d["state"],"action":name,"spec":a,"children":children}),
    )
}
impl Catalog {
    pub fn template(&self, app: &str, name: &str, agent: bool) -> Result<V> {
        let index: Index = self
            .apps
            .iter()
            .chain(&self.descriptions)
            .map(|m| (m.id.as_str(), m))
            .collect();
        expand(&index, app, name, agent, &mut Vec::new(), &mut 32)
    }
}
pub(super) fn invalid(
    entries: &[(std::path::PathBuf, Manuscript)],
    duplicates: &std::collections::BTreeSet<String>,
) -> BTreeMap<String, String> {
    let index: Index = entries
        .iter()
        .filter(|(_, m)| !duplicates.contains(&m.id))
        .map(|(_, m)| (m.id.as_str(), m))
        .collect();
    let mut bad = BTreeMap::new();
    for (id, m) in &index {
        if m.definition.is_none() {
            continue;
        }
        for (name, a) in &m.actions {
            if let Err(e) = expand(&index, id, name, a.agent, &mut Vec::new(), &mut 32) {
                bad.insert(id.to_string(), e);
                break;
            }
        }
    }
    loop {
        let n = bad.len();
        for (id, m) in &index {
            if m.actions.values().any(|a| {
                a.run["steps"].as_array().is_some_and(|steps| {
                    steps
                        .iter()
                        .any(|s| s["target"].as_str().is_some_and(|k| bad.contains_key(k)))
                })
            }) {
                bad.insert(id.to_string(), "依赖已停用".into());
            }
        }
        if bad.len() == n {
            break;
        }
    }
    bad
}

/// 对已展开计划中的一步求值。results 只能是同一请求按序验证过的输出。
pub fn step_args(node: &V, index: usize, args: &V, state: &V, results: &[V]) -> Result<V> {
    check(results.len() == index, "步骤尚未验证")?;
    let parent = &node["spec"];
    let params = normalize(&parent["parameters"], args)?;
    let step = node["children"].get(index).ok_or("步骤不存在")?;
    let mut resolved = json!({});
    for (k, x) in obj(&parent["run"]["steps"][index]["args"])? {
        let value = if let Some(field) = x["state"].as_str() {
            check(accepts(&node["state"][field], &state[field]), "状态缺失")?;
            &state[field]
        } else if let Some(field) = x["param"].as_str() {
            &params[field]
        } else if let Some(i) = x["step"].as_u64() {
            let i = usize::try_from(i).map_err(|_| "步骤索引过大")?;
            let r = results.get(i).ok_or("结果尚未验证")?;
            let field = id(&x["field"])?;
            check(
                accepts(&node["children"][i]["spec"]["returns"][field], &r[field]),
                "结果错误",
            )?;
            &r[field]
        } else {
            x
        };
        resolved[k] = value.clone();
    }
    normalize(&step["spec"]["parameters"], &resolved)
}

impl Manuscript {
    /// 表单只含展示语义与输入约束，不带执行器、步骤或状态源。
    pub fn form(&self) -> Result<Vec<V>> {
        let d = self.definition.as_ref().ok_or("v1 不提供表单")?;
        let primary = d["ui"]["primary"].as_str();
        let mut forms = Vec::new();
        for (name, a) in obj(&d["actions"])? {
            let params = obj(&a["parameters"])?;
            let mut fields = Vec::new();
            if primary == Some(name)
                && let Some(hints) = d["ui"]["fields"].as_array()
            {
                for hint in hints {
                    let k = id(&hint["parameter"])?;
                    fields.push(
                        json!({"parameter":k,"spec":params[k],"presentation":hint["presentation"]}),
                    );
                }
            }
            for (k, spec) in params {
                if !fields.iter().any(|f| f["parameter"] == *k) {
                    fields.push(json!({"parameter":k,"spec":spec,"presentation":null}));
                }
            }
            forms.push(json!({"action":name,"label":a["label"],"fields":fields}));
        }
        forms.sort_by_key(|f| f["action"].as_str() != primary);
        Ok(forms)
    }
}

impl Catalog {
    /// 合并完全相同的组件版本。下载地址、信任根与运行权限由安装宿主提供。
    pub fn bridge_plan(&self) -> Result<V> {
        let mut plan = json!({});
        for app in self.apps.iter().chain(&self.descriptions) {
            let Some(deps) = app
                .definition
                .as_ref()
                .and_then(|d| d["bridges"].as_array())
            else {
                continue;
            };
            for dep in deps {
                let name = id(&dep["id"])?;
                let refs = plan
                    .as_object_mut()
                    .unwrap()
                    .entry(name)
                    .or_insert(json!([]))
                    .as_array_mut()
                    .unwrap();
                check(
                    refs.first().is_none_or(|v| v["version"] == dep["version"]),
                    "桥接版本冲突",
                )?;
                refs.push(dep.clone());
            }
        }
        Ok(plan)
    }
}
