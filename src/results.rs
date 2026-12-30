//! 对已展开的本地计划检查业务条件。可信采样、超时和文件比对由宿主负责。
use super::{Result, V, accepts, check, id, locate, normalize, obj};
use serde_json::json;

/// 宿主已核实请求、目标、时限和来源的单次证据。不得使用执行前缓存或传输回执。
#[derive(Debug)]
pub enum Evidence<'a> {
    State(&'a V),
    Receipt(bool),
    Probe {
        output: &'a V,
        same_bytes: Option<bool>,
    },
}

fn integer(value: &V) -> Option<i64> {
    if let Some(s) = value.as_str() {
        let n = s.parse::<i64>().ok()?;
        (n.to_string() == s || s == "-0").then_some(n)
    } else {
        value.as_i64()
    }
}

fn probe_matches(test: &V, data: &V) -> Option<bool> {
    let mut actual = data;
    for part in test["path"].as_array()? {
        actual = if let Some(key) = part.as_str() {
            actual.get(key)?
        } else {
            actual.get(usize::try_from(part.as_u64()?).ok()?)?
        };
    }
    Some(if let Some(expected) = test.get("equals") {
        actual == expected
    } else {
        integer(actual)? > test["integer_gt"].as_i64()?
    })
}

/// 仅返回通过业务条件和类型检查的叶子输出。无验证声明时不能据此宣称成功。
pub fn verify_result(node: &V, args: &V, evidence: Evidence<'_>, outputs: &V) -> Result<V> {
    let spec = &node["spec"];
    check(spec["run"]["type"] == "call", "需要叶子动作")?;
    let params = normalize(&spec["parameters"], args)?;
    let verify = &spec["verify"];
    let verified = match evidence {
        Evidence::State(state) => {
            let field = id(&verify["field"])?;
            let expected = &verify["equals"];
            let expected = match expected.get("param") {
                Some(key) => &params[id(key)?],
                None => expected,
            };
            accepts(&node["state"][field], &state[field]) && state[field] == *expected
        }
        Evidence::Receipt(ok) => verify["receipt"] == true && ok,
        Evidence::Probe { output, same_bytes } => {
            let tests = verify["probe"]["checks"].as_array().ok_or("未声明探针")?;
            !tests.is_empty()
                && tests
                    .iter()
                    .all(|test| probe_matches(test, output) == Some(true))
                && (verify.get("same_bytes").is_none() || same_bytes == Some(true))
        }
    };
    check(verified, "业务验证未通过")?;
    normalize(&spec["returns"], outputs)
}

/// 具名返回和末步同名返回共用导入时的解析规则。
pub(super) fn return_slots(spec: &V) -> Result<Vec<(&str, usize, String)>> {
    let steps = spec["run"]["steps"].as_array().ok_or("缺少步骤")?;
    let last = steps.len().checked_sub(1).ok_or("缺少步骤")?;
    let names = steps
        .iter()
        .enumerate()
        .filter_map(|(i, s)| s["id"].as_str().map(|n| (n.to_owned(), i)))
        .collect();
    obj(&spec["returns"])?
        .iter()
        .map(|(k, t)| {
            let (i, field) = if let Some(pair) = t.get("from") {
                locate(pair, &names)?
            } else {
                (last, k.clone())
            };
            Ok((k.as_str(), i, field))
        })
        .collect()
}

pub(super) fn check_results(node: &V, results: &[V]) -> Result<()> {
    for (i, output) in results.iter().enumerate() {
        let specs = obj(&node["children"][i]["spec"]["returns"])?;
        check(
            obj(output)?.len() == specs.len() && specs.iter().all(|(k, t)| accepts(t, &output[k])),
            "步骤返回字段或类型错误",
        )?;
    }
    Ok(())
}

/// 按声明投影已验证的子结果，拒绝缺步、额外输出或错误类型。不能证明结果来源。
pub fn sequence_outputs(node: &V, results: &[V]) -> Result<V> {
    let spec = &node["spec"];
    check(
        node["children"]
            .as_array()
            .is_some_and(|v| v.len() == results.len())
            && spec["run"]["type"] == "sequence",
        "组合尚未完成",
    )?;
    check_results(node, results)?;
    let mut out = json!({});
    for (name, i, field) in return_slots(spec)? {
        out[name] = results.get(i).ok_or("缺少结果")?[field].clone();
    }
    normalize(&spec["returns"], &out)
}
