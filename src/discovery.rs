//! 面向宿主的动作发现。展示数据和适配器需求分开，二者都不代表授权。
use super::{Action, Catalog, Recipe, capability, enabled};
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Caller {
    Manual,
    Agent,
}

/// 只借用语义字段。v1 没有参数定义，v2 的无参动作返回空对象。
#[derive(Debug, Serialize, PartialEq)]
pub struct ActionInfo<'a> {
    pub id: &'a str,
    pub label: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub implements: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parameters: Option<&'a Value>,
}

/// 单个动作对当前实例的要求，仅供目标宿主在本地检查。Read 包括验证回读。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Requirement<'a> {
    Read { provider: &'a str, field: &'a str },
    Call { executor: &'a str, method: &'a str },
    Program(&'a str),
    Probe(&'a str),
    SameBytes,
    Receipt,
    Sequence,
    Legacy(&'a str),
}

/// 已完成静态展开和根参数检查的本地计划。仍需逐步核验状态、目标、资源和权限。
#[derive(Debug, PartialEq)]
pub struct PreparedPlan {
    pub args: Value,
    pub template: Value,
    sources: BTreeMap<String, String>,
}

impl PreparedPlan {
    /// 仅复核整棵依赖树的描述内容。调用前仍须重新核实实例、状态和授权。
    pub fn matches_catalog(&self, catalog: &Catalog) -> bool {
        self.sources.iter().all(|(id, digest)| {
            catalog
                .recipe(id)
                .is_some_and(|r| r.source_digest == *digest)
        })
    }
}

impl Recipe {
    fn info<'a>(&'a self, id: &'a str, action: &'a Action) -> ActionInfo<'a> {
        let spec = self.action(id);
        ActionInfo {
            id,
            label: &action.label,
            implements: spec.and_then(|a| a["implements"].as_str()),
            parameters: spec.and_then(|a| a.get("parameters")),
        }
    }

    /// 静态清单，包括私有和未绑定的动作，仅供本机检查。
    pub fn declared_actions(&self) -> impl Iterator<Item = ActionInfo<'_>> {
        self.actions.iter().map(|(id, a)| self.info(id, a))
    }

    /// 已知状态和调用来源下的候选。按动作 ID 排序，与键表无关。
    pub fn available_actions<'a>(
        &'a self,
        state: &'a Value,
        caller: Caller,
    ) -> impl Iterator<Item = ActionInfo<'a>> {
        self.actions
            .iter()
            .filter(move |(_, a)| self.visible(a, state, caller))
            .map(|(id, a)| self.info(id, a))
    }

    pub fn action_for(&self, id: &str, state: &Value, caller: Caller) -> Option<ActionInfo<'_>> {
        let (id, a) = self.actions.get_key_value(id)?;
        self.visible(a, state, caller).then(|| self.info(id, a))
    }

    pub(super) fn visible(&self, a: &Action, state: &Value, caller: Caller) -> bool {
        (caller == Caller::Manual || a.agent)
            && enabled(a, state)
            && a.state_args.iter().all(|key| {
                self.definition
                    .as_ref()
                    .is_some_and(|d| capability::accepts(&d["state"][key], &state[key]))
            })
    }

    /// 按稳定 ID 准备参数。v1 只接受空参数，不把旧执行声明转换成 v2 协议。
    pub fn prepare_action(
        &self,
        id: &str,
        args: &Value,
        state: &Value,
        caller: Caller,
    ) -> Result<Value, String> {
        let a = self.actions.get(id).ok_or("未知动作")?;
        if caller == Caller::Agent && !a.agent {
            return Err("私有动作".into());
        }
        if !self.visible(a, state, caller) {
            return Err("状态未知或条件不满足".into());
        }
        match self.action(id) {
            Some(spec) => capability::normalize(&spec["parameters"], args),
            None if args.as_object().is_some_and(|m| m.is_empty()) => Ok(json!({})),
            None => Err("旧版动作不接受参数".into()),
        }
    }

    /// 单次采样中的协议字段映射为逻辑状态。不复用上一次的值。
    pub fn project_state(&self, samples: &Value) -> Value {
        let mut state = json!({});
        if let Some(d) = &self.definition {
            for (key, t) in d["state"].as_object().unwrap() {
                let value = &samples[t["provider"].as_str().unwrap()][t["field"].as_str().unwrap()];
                if capability::accepts(t, value) {
                    state[key] = value.clone();
                }
            }
        }
        state
    }

    /// 按提供者去重，返回条件和步骤实参所需字段。验证时应另取新样本。
    pub fn needed(&self, name: &str) -> BTreeMap<String, Vec<String>> {
        let mut groups = BTreeMap::<String, Vec<String>>::new();
        if let Some(d) = &self.definition
            && let Some(a) = self.actions.get(name)
        {
            for key in a.when.keys().chain(&a.state_args) {
                let t = &d["state"][key];
                let fields = groups
                    .entry(t["provider"].as_str().unwrap().into())
                    .or_default();
                let field = t["field"].as_str().unwrap();
                if !fields.iter().any(|f| f == field) {
                    fields.push(field.into());
                }
            }
        }
        groups
    }

    /// 仅列本层需要的适配能力。组合的所有子动作由 Catalog::plan 逐个交给宿主筛选。
    pub fn requirements(&self, id: &str) -> Option<Vec<Requirement<'_>>> {
        let a = self.actions.get(id)?;
        let run = &a.run;
        let Some(d) = &self.definition else {
            return Some(vec![Requirement::Legacy(run["type"].as_str()?)]);
        };
        let verify = &d["actions"][id]["verify"];
        let mut items = Vec::new();
        let mut reads = BTreeSet::new();
        for key in a
            .when
            .keys()
            .chain(&a.state_args)
            .map(String::as_str)
            .chain(verify["field"].as_str())
        {
            let t = &d["state"][key];
            let provider = t["provider"].as_str()?;
            let field = t["field"].as_str()?;
            if reads.insert((provider, field)) {
                items.push(Requirement::Read { provider, field });
            }
        }
        if run["type"] == "sequence" {
            items.push(Requirement::Sequence);
        } else {
            items.push(Requirement::Call {
                executor: run["executor"].as_str()?,
                method: run["method"].as_str()?,
            });
        }
        if let Some(program) = run["program"].as_str() {
            items.push(Requirement::Program(program));
        }
        if let Some(probe) = verify["probe"]["program"].as_str() {
            items.push(Requirement::Probe(probe));
        }
        if verify.get("same_bytes").is_some() {
            items.push(Requirement::SameBytes);
        }
        if verify["receipt"] == true {
            items.push(Requirement::Receipt);
        }
        Some(items)
    }

    /// 调用方只能缩小公开动作集，参数与动作同步过滤。
    pub fn context_for(&self, state: &Value, mut keep: impl FnMut(&str) -> bool) -> Value {
        let actions: BTreeMap<_, _> = self
            .available_actions(state, Caller::Agent)
            .filter(|a| keep(a.id))
            .map(|a| (a.id, a.label))
            .collect();
        let mut visible = json!({});
        if let Some(d) = &self.definition {
            for (k, t) in d["state"].as_object().unwrap() {
                if t["agent"] == true && capability::accepts(t, &state[k]) {
                    visible[k] = state[k].clone();
                }
            }
            let mut parameters = json!({});
            for k in actions.keys() {
                let spec = &d["actions"][k]["parameters"];
                if spec.as_object().is_some_and(|o| !o.is_empty()) {
                    parameters[k] = spec.clone();
                }
            }
            return json!({"app":self.id,"summary":d["summary"],"manual":self.manual,
                "state":visible,"actions":actions,"parameters":parameters});
        }
        if let Some(mode) = state.get("mode").and_then(Value::as_str) {
            visible["mode"] = mode.into()
        }
        json!({"app":self.id,"manual":self.manual,"state":visible,"actions":actions})
    }
}

impl Catalog {
    /// 只查唯一身份，包含无启动项的服务和应用。
    pub fn recipe(&self, id: &str) -> Option<&Recipe> {
        let mut found = self
            .apps
            .iter()
            .chain(&self.descriptions)
            .filter(|r| r.id == id);
        let first = found.next()?;
        found.next().is_none().then_some(first)
    }

    /// v2 根动作按当前快照准备。回调须核对每层的目标、支持范围及宿主策略。
    pub fn plan(
        &self,
        app: &str,
        name: &str,
        args: &Value,
        state: &Value,
        caller: Caller,
        mut allow: impl FnMut(&Recipe, &str) -> bool,
    ) -> Result<PreparedPlan, String> {
        let index = self.unique_index();
        let root = index.get(app).ok_or("定义缺失或冲突")?;
        let args = root.prepare_action(name, args, state, caller)?;
        let template = capability::template(&index, app, name, caller == Caller::Agent)?;
        let mut sources = BTreeMap::new();
        let mut pending = vec![&template];
        while let Some(node) = pending.pop() {
            let recipe = index[node["id"].as_str().unwrap()];
            sources.insert(recipe.id.clone(), recipe.source_digest.clone());
            let action = node["action"].as_str().unwrap();
            if !allow(recipe, action) {
                return Err(format!("宿主未开放动作 {}.{action}", recipe.id));
            }
            pending.extend(node["children"].as_array().unwrap().iter().rev());
        }
        Ok(PreparedPlan {
            args,
            template,
            sources,
        })
    }
}
