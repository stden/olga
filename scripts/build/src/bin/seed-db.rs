use anyhow::Result;
use serde_json::json;
use site_tools::{catalog::call, root};

fn main() -> Result<()> {
    let report = call(root(), "catalog", "refreshCatalog", json!([]))?;
    println!("{report:#}");
    Ok(())
}
