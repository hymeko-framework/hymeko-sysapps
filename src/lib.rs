//! The CLI and the browser pass the same two source strings to HyMeKo.
use hymeko::expansion::{ProgramView, Rewrite, SourceRewrite, SourceSnapshot, Value};
use hymeko::module_store::{execution::CompiledModel, source_provider::MemProvider};
use hymeko::util::real_parser::RealParser;
use hymeko_query::pattern::{Binding, Matcher, PatternQuery, RuleStage};

fn compile(name: &str, source: &str) -> Result<CompiledModel, String> {
    let files = MemProvider::default().with_file(name, source.to_owned());
    CompiledModel::compile(files, RealParser, name.as_ref())
        .map_err(|error| format!("{name}: {error:?}"))
}

fn display(binding: &Binding) -> String {
    match binding {
        Binding::Decl(path) | Binding::Value(Value::Path(path)) => path.clone(),
        Binding::Value(Value::Num(n)) => n.to_string(),
        Binding::Value(Value::Str(s)) => format!("{s:?}"),
        Binding::Value(value) => format!("{value:?}"),
    }
}

/// Return one line per match. A match with no variables still counts.
#[cfg_attr(target_arch = "wasm32", wasm_bindgen::prelude::wasm_bindgen)]
pub fn query(host: &str, pattern: &str) -> Result<String, String> {
    let graph = compile("host.hymeko", host)?;
    let model = compile("pattern.hymeko", pattern)?;
    let data = ProgramView::read(&graph).map_err(|e| e.to_string())?;
    let view = ProgramView::read(&model).map_err(|e| e.to_string())?;
    let query = PatternQuery::new(&view).map_err(|e| e.to_string())?;
    let found = Matcher::new(data.root_items()).matches(&query);
    if found.is_empty() {
        return Ok("(no matches)".into());
    }
    let mut lines = Vec::new();
    for row in found {
        let fields: Vec<_> = row
            .bindings
            .iter()
            .filter(|(key, _)| key.starts_with('?'))
            .map(|(key, value)| format!("{key} = {}", display(value)))
            .collect();
        lines.push(if fields.is_empty() {
            "(match)".into()
        } else {
            fields.join(", ")
        });
    }
    lines.sort();
    Ok(lines.join("\n"))
}

/// Execute a single rewrite stage in memory and return the resulting source.
#[cfg_attr(target_arch = "wasm32", wasm_bindgen::prelude::wasm_bindgen)]
pub fn rewrite(host: &str, rule: &str) -> Result<String, String> {
    let model = compile("rule.hymeko", rule)?;
    let view = ProgramView::read(&model).map_err(|e| e.to_string())?;
    let stage = RuleStage::new("review", &view).map_err(|e| e.to_string())?;
    let input = MemProvider::default().with_file("host.hymeko", host.to_owned());
    let snapshot = SourceSnapshot::new(input, "host.hymeko");
    match SourceRewrite::new()
        .then(&stage)
        .run(&snapshot)
        .map_err(|e| e.to_string())?
    {
        Rewrite::Unchanged(_) => Ok(host.to_owned()),
        Rewrite::Rewritten { source, .. } => Ok(source),
    }
}
