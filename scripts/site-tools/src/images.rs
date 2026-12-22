use crate::{entries, re};
use anyhow::{Result, ensure};
use std::path::Path;

pub const HOME_CSS_LIMIT: u64 = 24 * 1024;
pub const DETAIL_CSS_LIMIT: u64 = 12 * 1024;

const SMALL: u64 = 25_000;
const STANDARD: u64 = 60_000;

fn hero_budget(width: u32, mobile_width: u32) -> u64 {
    if width <= mobile_width {
        150_000
    } else {
        300_000
    }
}

pub fn image_budget(name: &str, width: u32) -> u64 {
    match name {
        // Hero variants through 1440w can be selected on high-density phones.
        "sunset-hero" => hero_budget(width, 1440),
        "featured-woods" if width == 600 => SMALL,
        _ if width <= 400 => SMALL,
        _ => STANDARD,
    }
}

#[derive(Clone, Copy)]
pub enum BudgetProfile {
    AllAssets,
    Client,
}

impl BudgetProfile {
    fn limit(self, name: &str) -> Option<u64> {
        match self {
            Self::AllAssets => {
                if !re!(r"(?i)\.(?:avif|gif|jpe?g|png|svg|webp)$").is_match(name) {
                    return None;
                }
                let Some(parts) = re!(r"^(.*)-(\d+)\.[^.]+$").captures(name) else {
                    return Some(STANDARD);
                };
                Some(image_budget(
                    &parts[1],
                    parts[2].parse().unwrap_or(u32::MAX),
                ))
            }
            // The browser check budgets only the variants used on the measured page profiles.
            Self::Client => {
                let parts = re!(r"^([a-zA-Z0-9_-]+)-(\d+)\.(avif|webp)$").captures(name)?;
                let width = parts[2].parse().unwrap_or(u32::MAX);
                match &parts[1] {
                    "sunset-hero" => Some(hero_budget(width, 960)),
                    _ if width <= 336 => Some(SMALL),
                    _ if &parts[3] == "avif" => Some(STANDARD),
                    _ => None,
                }
            }
        }
    }

    pub fn images(self, root: &Path) -> Result<Vec<(String, u64)>> {
        let mut files = Vec::new();
        for entry in entries(&root.join("assets"))? {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if let Some(limit) = self.limit(&name)
                && (matches!(self, Self::Client) || entry.path().is_file())
            {
                files.push((format!("assets/{name}"), limit));
            }
        }
        files.sort();
        Ok(files)
    }
}

pub fn verify_size(label: &str, size: u64, budget: u64) -> Result<()> {
    ensure!(
        size <= budget,
        "{label} weighs {size} B (budget {budget} B)"
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn client_and_asset_checks_keep_distinct_coverage() {
        use BudgetProfile::{AllAssets, Client};
        for (file, asset, client) in [
            ("sunset-hero-1280.webp", Some(150_000), Some(300_000)),
            ("body-960.webp", Some(60_000), None),
            ("body-360.avif", Some(25_000), Some(60_000)),
            ("extra.svg", Some(60_000), None),
            ("widget.js", None, None),
        ] {
            assert_eq!(AllAssets.limit(file), asset);
            assert_eq!(Client.limit(file), client);
        }
    }

    #[test]
    fn image_boundaries_and_mobile_variants() {
        assert_eq!(image_budget("body", 400), 25_000);
        assert_eq!(image_budget("body", 401), 60_000);
        assert_eq!(image_budget("featured-woods", 600), 25_000);
        assert_eq!(image_budget("sunset-hero", 1440), 150_000);
        assert_eq!(image_budget("sunset-hero", 1441), 300_000);
        assert!(verify_size("x", 5, 5).is_ok());
        assert!(verify_size("x", 6, 5).is_err());
    }
}
