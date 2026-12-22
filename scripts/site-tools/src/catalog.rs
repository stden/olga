//! Reuse the MCP server's catalog parser, indexes and PostgreSQL API from build tools.
//! Pass data as JSON over stdin so document size is independent of argv limits.
use anyhow::{Context, Result};
use serde_json::{Value, json};
use std::path::Path;

pub fn call(root: &Path, module: &str, method: &str, args: Value) -> Result<Value> {
    let mut results = call_all(root, module, &[(method, args)])?;
    Ok(results.remove(0))
}

/// Call several functions of one module in a single Node process, in order.
pub fn call_all(root: &Path, module: &str, calls: &[(&str, Value)]) -> Result<Vec<Value>> {
    let methods = calls.iter().map(|(m, _)| *m).collect::<Vec<_>>().join(", ");
    let bytes = crate::run_filter(
        root,
        "node",
        &[
            "--input-type=module",
            "-e",
            r#"import {readFileSync} from 'node:fs';
               const api=await import(process.argv[1]);
               const calls=JSON.parse(readFileSync(0,'utf8'));
               const results = [];
               for (const [method,args] of calls) results.push(await api[method](...args) ?? null);
               process.stdout.write(JSON.stringify(results));"#,
            &format!("./mcp-server/{module}.mjs"),
        ],
        json!(calls).to_string().as_bytes(),
    )
    .with_context(|| format!("MCP {module}.{methods} failed"))?;
    serde_json::from_slice(&bytes).with_context(|| format!("reading {module}.{methods}"))
}

pub fn load_catalog(root: &Path) -> Result<Value> {
    call(root, "catalog", "loadCatalog", json!([]))
}
