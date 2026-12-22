use anyhow::{Context, Result, bail, ensure};
use site_tools::{images::image_budget, root};
use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};

const STANDARD: &[u32] = &[320, 360, 400, 640, 960];
const FEATURED: &[u32] = &[320, 360, 400, 640, 720];
const GROUPS: &[(&str, &[u32])] = &[
    ("sunset-hero", &[320, 640, 960, 1280, 1320, 1440]),
    ("body", STANDARD),
    ("consciousness", STANDARD),
    ("contact", STANDARD),
    ("energy", STANDARD),
    ("featured-contact", FEATURED),
    ("featured-lake", FEATURED),
    ("featured-lotus", FEATURED),
    ("featured-woods", &[320, 360, 400, 600, 640, 720]),
];

#[derive(Clone, Copy)]
enum ImageFormat {
    WebP,
    Avif,
}

impl ImageFormat {
    fn extension(self) -> &'static str {
        match self {
            Self::WebP => "webp",
            Self::Avif => "avif",
        }
    }
}

fn encode(
    master: &Path,
    target: &Path,
    width: u32,
    format: ImageFormat,
    limit: u64,
) -> Result<u64> {
    let start_quality = match format {
        ImageFormat::WebP => 80,
        ImageFormat::Avif => 58,
    };
    for quality in (30..=start_quality).rev().step_by(2) {
        let mut cmd = Command::new("magick");
        cmd.arg(master)
            .args(["-strip", "-resize", &format!("{width}x>")]);
        if matches!(format, ImageFormat::WebP) {
            cmd.args(["-define", "webp:method=6"]);
            if quality < start_quality {
                cmd.args([
                    "-define",
                    &format!("webp:target-size={}", limit - 100),
                    "-define",
                    "webp:pass=10",
                ]);
            }
        }
        let status = cmd
            .arg("-quality")
            .arg(quality.to_string())
            .arg(target)
            .status()?;
        ensure!(
            status.success(),
            "ImageMagick failed to encode {}",
            target.display()
        );
        let size = fs::metadata(target)?.len();
        if size <= limit {
            return Ok(size);
        }
    }
    bail!("Could not encode {} within {limit} B", target.display());
}

fn paths(mut args: impl Iterator<Item = PathBuf>) -> (PathBuf, PathBuf) {
    let source = args.next().unwrap_or_else(|| root().join("assets"));
    let output = args.next().unwrap_or_else(|| root().join("assets"));
    (source, output)
}

fn main() -> Result<()> {
    let (source, output) = paths(env::args_os().skip(1).map(PathBuf::from));
    fs::create_dir_all(&output)?;
    let stage = tempfile::Builder::new()
        .prefix(".image-stage-")
        .tempdir_in(&output)?;
    let mut generated = Vec::new();
    for &(name, widths) in GROUPS {
        let master = source.join(format!("{name}-{}.webp", widths.last().unwrap()));
        let identified = Command::new("magick")
            .args(["identify", "-format", "%w"])
            .arg(&master)
            .output()
            .context("ImageMagick (magick) is required")?;
        ensure!(
            identified.status.success(),
            "Cannot identify {}: {}",
            master.display(),
            String::from_utf8_lossy(&identified.stderr)
        );
        let actual: u32 = String::from_utf8_lossy(&identified.stdout).trim().parse()?;
        for &width in widths {
            if width > actual {
                continue;
            }
            for format in [ImageFormat::WebP, ImageFormat::Avif] {
                let file = format!("{name}-{width}.{}", format.extension());
                // Existing renditions are deployed at immutable URLs.
                if output.join(&file).exists() {
                    continue;
                }
                let size = encode(
                    &master,
                    &stage.path().join(&file),
                    width,
                    format,
                    image_budget(name, width),
                )?;
                println!("{file}: {size} B");
                generated.push(file);
            }
        }
    }
    for file in &generated {
        fs::rename(stage.path().join(file), output.join(file))?;
    }
    println!("Generated {} missing variants.", generated.len());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_paths_point_to_the_site_assets() {
        let assets = root().join("assets");
        assert_eq!(paths(std::iter::empty()), (assets.clone(), assets));
    }
}
