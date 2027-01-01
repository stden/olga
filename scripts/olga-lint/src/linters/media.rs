use crate::model::{Category, LintContext, MediaKind};

fn check_asset(ctx: &mut LintContext, rel: &str, url: &str, source_label: &str) {
    if let Some(rest) = url.strip_prefix('/')
        && rest.starts_with("assets/")
    {
        let path = rest.split_once(['?', '#']).map_or(rest, |(path, _)| path);
        if ctx.disk_files.contains(path) {
            ctx.pass(Category::Media);
        } else {
            ctx.error(
                Category::Media,
                "media.missing-asset",
                rel,
                format!("Отсутствует файл изображения из {source_label}: {url}"),
            );
        }
    }
}

fn check_asset_srcset(ctx: &mut LintContext, rel: &str, srcset: &str, source_label: &str) {
    for part in srcset.split(',') {
        if let Some(candidate) = part.split_whitespace().next() {
            check_asset(ctx, rel, candidate, source_label);
        }
    }
}

fn is_legacy_raster(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    lower.ends_with(".jpg") || lower.ends_with(".jpeg") || lower.ends_with(".png")
}

pub fn check(ctx: &mut LintContext) {
    for i in 0..ctx.pages.len() {
        let rel = ctx.pages[i].rel_path.clone();
        let imgs = ctx.pages[i].doc.imgs.clone();
        let source_srcsets = ctx.pages[i].doc.source_srcsets.clone();
        let links = ctx.pages[i].doc.links.clone();
        let embeds = ctx.pages[i].doc.media_embeds.clone();

        for img in &imgs {
            if img.width.is_empty() || img.height.is_empty() {
                ctx.error(
                    Category::Media,
                    "media.img-dimensions",
                    &rel,
                    format!("<img> без width или height: <{}>", img.snippet),
                );
            } else {
                ctx.pass(Category::Media);
            }

            if img.alt.is_none() {
                ctx.error(
                    Category::Media,
                    "media.img-alt",
                    &rel,
                    format!("<img> без атрибута alt: <{}>", img.snippet),
                );
            } else {
                ctx.pass(Category::Media);
            }

            check_asset(ctx, &rel, &img.src, "src");

            if is_legacy_raster(&img.src)
                && source_srcsets.is_empty()
                && !img.srcset.contains(".webp")
            {
                ctx.warn(
                    Category::Media,
                    "media.legacy-raster-format",
                    &rel,
                    format!("Изображение {} без WebP/AVIF альтернативы.", img.src),
                );
            }

            if img.src.contains("sunset-hero") && img.loading.eq_ignore_ascii_case("lazy") {
                ctx.error(
                    Category::Media,
                    "media.lcp-hero-lazy",
                    &rel,
                    format!(
                        "LCP Hero-изображение {} не должно использовать loading=\"lazy\".",
                        img.src
                    ),
                );
            }

            if !img.srcset.is_empty() {
                check_asset_srcset(ctx, &rel, &img.srcset, "<img> srcset");
            }
        }

        for srcset in &source_srcsets {
            check_asset_srcset(ctx, &rel, srcset, "<source> srcset");
        }

        for link in &links {
            if link.rel.eq_ignore_ascii_case("preload") && !link.imagesrcset.is_empty() {
                check_asset_srcset(ctx, &rel, &link.imagesrcset, "<link preload> imagesrcset");
            }
        }

        for embed in &embeds {
            match embed.kind {
                MediaKind::Audio | MediaKind::Video => {
                    if !embed.preload.eq_ignore_ascii_case("none") {
                        ctx.warn(
                            Category::Media,
                            "media.embed-lazy-preload",
                            &rel,
                            format!("<{}> ({}) должен использовать preload=\"none\" / отложенную загрузку.", embed.kind.tag_name(), embed.src),
                        );
                    } else {
                        ctx.pass(Category::Media);
                    }
                }
                MediaKind::Iframe => {
                    if !embed.loading.eq_ignore_ascii_case("lazy") {
                        ctx.warn(
                            Category::Media,
                            "media.iframe-lazy",
                            &rel,
                            format!(
                                "<iframe> ({}) должен использовать loading=\"lazy\".",
                                embed.src
                            ),
                        );
                    } else {
                        ctx.pass(Category::Media);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::linters::make_page;
    use crate::test_support::context;
    use std::collections::HashSet;

    #[test]
    fn checks_asset_paths_without_query_or_fragment() {
        let html = r#"<head>
  <link rel="preload" imagesrcset="/assets/ok.webp?v=1#preview 1x">
</head><body>
  <source srcset="/assets/ok.webp#preview 1x, /assets/missing.webp?v=2 2x">
  <img src="/assets/ok.webp?v=1" srcset="/assets/ok.webp#preview 1x" width="100" height="100" alt="">
</body>"#;
        let mut ctx = context(Category::Media, vec![make_page("index.html", html)]);
        ctx.disk_files.insert("assets/ok.webp".into());
        check(&mut ctx);

        assert_eq!(ctx.findings.len(), 1, "{:?}", ctx.findings);
        assert_eq!(ctx.findings[0].rule, "media.missing-asset");
        assert!(ctx.findings[0].message.contains("/assets/missing.webp?v=2"));
    }

    #[test]
    fn covers_srcset_legacy_raster_lcp_hero_preload_and_embeds() {
        let html1 = r#"<!DOCTYPE html>
<html lang="ru">
<head>
  <link rel="preload" imagesrcset="/assets/ok.webp 1x, /assets/missing_preload.webp 2x, /other/skip.webp 1x, https://cdn.example/x.webp 1x, ">
  <link rel="preload" href="/assets/app.css">
  <link rel="canonical" href="http://osancara.com/">
</head>
<body>
  <img src="/assets/photo.jpg" width="200" height="100" alt="JPG без webp">
  <img src="/assets/photo2.jpeg" width="200" height="" alt="Без height" srcset="/assets/ok.webp 1x, /assets/missing_srcset.webp 2x">
  <img src="/assets/photo3.png" width="200" height="100" alt="PNG">
  <img src="/assets/sunset-hero.webp" width="1200" height="800" alt="Hero lazy" loading="lazy">
  <img src="/assets/sunset-hero.webp" width="1200" height="800" alt="Hero eager" loading="eager">
  <img src="/other/local.svg" width="20" height="20" alt="Non-assets root path">
  <img src="https://cdn.example/pic.webp" width="20" height="20" alt="External">
  <audio preload="none" src="/media/a.mp3"></audio>
  <video preload="auto" src="/media/v.mp4"></video>
  <iframe src="https://example.com/1"></iframe>
  <iframe loading="lazy" src="https://example.com/2"></iframe>
  <object data="/media/a.swf"></object>
</body>
</html>"#;
        let home = make_page("index.html", html1);
        assert_eq!(home.doc.media_embeds.len(), 4);

        // Second page WITH <source srcset=...> so legacy raster inside <picture> passes without warning
        let html2 = r#"<body>
  <picture>
    <source srcset="/assets/ok.webp 1x, /assets/missing_source.webp 2x">
    <img src="/assets/fallback.jpg" width="100" height="100" alt="With picture source">
  </picture>
</body>"#;
        let pages = vec![home, make_page("about/index.html", html2)];

        let disk_files: HashSet<String> = [
            "assets/ok.webp".to_string(),
            "assets/photo.jpg".to_string(),
            "assets/photo2.jpeg".to_string(),
            "assets/photo3.png".to_string(),
            "assets/sunset-hero.webp".to_string(),
            "assets/fallback.jpg".to_string(),
        ]
        .into_iter()
        .collect();

        let mut ctx = context(Category::Media, pages);
        ctx.disk_files = disk_files;
        check(&mut ctx);

        let rules = ctx.rule_ids();
        assert!(rules.contains("media.img-dimensions"));
        assert!(rules.contains("media.missing-asset"));
        assert!(rules.contains("media.legacy-raster-format"));
        assert!(rules.contains("media.lcp-hero-lazy"));
        assert!(rules.contains("media.embed-lazy-preload"));
        assert!(rules.contains("media.iframe-lazy"));
    }
}
