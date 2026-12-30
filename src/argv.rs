//! 有限的进程描述。参数以单独元素投影，可信策略、文件描述符和程序解析留给宿主。
use super::{Result, V, check, id, ident, obj, option, shape, valid};
fn mapping(v: &V, params: &V, suffix: bool) -> Result<()> {
    shape(v, "param map")?;
    let t = &params[id(&v["param"])?];
    let values = t["values"].as_array().ok_or("查表要求枚举")?;
    let map = obj(&v["map"])?;
    check(
        t["type"] == "enum"
            && map.len() == values.len()
            && values.iter().all(|k| {
                map.get(option(k).as_str().unwrap())
                    .and_then(V::as_str)
                    .is_some_and(|s| {
                        if suffix {
                            suffix_ok(s)
                        } else {
                            valid(s) && !s.starts_with('-')
                        }
                    })
            }),
        "枚举映射必须完整且安全",
    )
}
fn suffix_ok(s: &str) -> bool {
    s.len() <= 80
        && s.len() > 1
        && s.starts_with(['.', '-', '_'])
        && s.bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
        && !s.contains("..")
}
fn vector(run: &V, params: &V, input: &str, output: &str, probe: bool) -> Result<()> {
    id(&run["program"])?;
    let items = run["argv"].as_array().ok_or("参数须为数组")?;
    check((1..=128).contains(&items.len()), "参数个数超限")?;
    let (mut reads, mut writes) = (0, 0);
    for x in items {
        if let Some(s) = x.as_str() {
            check(valid(s) && s.len() <= 4096, "无效字面量")?;
        } else if x.get("map").is_some() {
            mapping(x, params, false)?;
        } else if obj(x)?.len() == 1 && x["output"] == output {
            writes += 1;
        } else if !probe && obj(x)?.len() == 1 && x["input"] == input {
            reads += 1;
        } else {
            return Err("未授权的参数引用".into());
        }
    }
    check(writes == 1 && (probe || reads == 1), "输入或输出槽位不完整")
}
pub(super) fn validate(a: &V) -> Result<()> {
    let run = &a["run"];
    shape(run, "type executor method program argv output")?;
    check(run["method"] == "run", "执行方法无效")?;
    let params = &a["parameters"];
    let out = &run["output"];
    shape(out, "from as suffix")?;
    let input = id(&out["from"])?;
    let output = id(&out["as"])?;
    check(
        params[input]["type"] == "resource"
            && obj(&a["returns"])?.len() == 1
            && a["returns"][output]["type"] == "resource",
        "输出必须对应资源",
    )?;
    if let Some(s) = out["suffix"].as_str() {
        check(suffix_ok(s), "无效后缀")?
    } else {
        mapping(&out["suffix"], params, true)?
    }
    vector(run, params, input, output, false)?;
    let v = &a["verify"];
    shape(v, "timeout_ms probe same_bytes")?;
    check(
        v.get("same_bytes").is_none_or(|slot| slot == input),
        "比对必须使用原输入槽位",
    )?;
    check(
        v["timeout_ms"]
            .as_u64()
            .is_some_and(|n| (1..=30000).contains(&n)),
        "探针期限无效",
    )?;
    let probe = &v["probe"];
    shape(probe, "program argv checks")?;
    vector(probe, params, input, output, true)?;
    let tests = probe["checks"].as_array().ok_or("缺少探针条件")?;
    check((1..=16).contains(&tests.len()), "探针条件数量无效")?;
    for test in tests {
        shape(test, "path equals integer_gt")?;
        let keys = test["path"].as_array().ok_or("缺少结果路径")?;
        check(
            (1..=8).contains(&keys.len())
                && keys.iter().all(|k| {
                    k.as_str().is_some_and(ident) || k.as_u64().is_some_and(|i| i <= 1024)
                }),
            "探针路径无效",
        )?;
        check(
            obj(test)?.len() == 2
                && (test["integer_gt"].is_i64()
                    || test["equals"].is_boolean()
                    || test["equals"].is_i64()
                    || test["equals"].as_str().is_some_and(valid)),
            "探针条件无效",
        )?;
    }
    Ok(())
}
