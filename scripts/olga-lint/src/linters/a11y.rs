use crate::model::{Category::A11y, LintContext};

/// Resolve references after parsing the whole page so forward references work.
pub fn check(ctx: &mut LintContext) {
    if !ctx.is_enabled(A11y) {
        return;
    }
    for i in 0..ctx.pages.len() {
        let file = ctx.pages[i].rel_path.clone();
        for (attribute, value) in ctx.pages[i].doc.id_references.clone() {
            if value.trim_ascii().is_empty() {
                ctx.error(
                    A11y,
                    "a11y.empty-reference",
                    &file,
                    format!("Атрибут {attribute} требует идентификатор элемента."),
                );
                continue;
            }

            // A label targets exactly one control. ARIA attributes here are ID lists.
            let targets = if attribute == "for" {
                vec![value.as_str()]
            } else {
                value.split_ascii_whitespace().collect()
            };
            for id in targets {
                let doc = &ctx.pages[i].doc;
                match doc.ids.get(id) {
                    None => ctx.error(
                        A11y,
                        "a11y.missing-target",
                        &file,
                        format!(r#"Атрибут {attribute} ссылается на отсутствующий элемент с id="{id}"."#),
                    ),
                    Some(1) if attribute == "for" && !doc.labelable_ids.contains(id) => {
                        ctx.error(
                            A11y,
                            "a11y.label-control",
                            &file,
                            format!(r#"Элемент с id="{id}" нельзя связать с подписью через <label for>."#),
                        );
                    }
                    Some(1) => ctx.pass(A11y),
                    Some(count) => ctx.error(
                        A11y,
                        "a11y.ambiguous-target",
                        &file,
                        format!(r#"Атрибут {attribute} ссылается на id="{id}", который встречается на странице {count} раз."#),
                    ),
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

    #[test]
    fn resolves_forward_references_entities_and_lists_in_document_order() {
        let page = make_page(
            "index.html",
            r#"
          <section aria-labelledby="Заголовок&#32;extra" aria-describedby="hint">
            <label FOR='field'>Имя</label>
            <input title="2 > 1" id=field>
            <button aria-controls="panel1   panel2">Подробнее</button>
            <div id="panel1"></div><div id="panel2"></div>
            <h2 id="Заголовок"></h2><i id="extra"></i><p id="hint"></p>
          </section>
          <label>Текст <textarea></textarea></label>
          <output for="field price"></output>
          <script>const text = '<label for="unused">';</script>
          <style>/* <div aria-controls="unused"> */</style>
          <!-- <i></i><label for="unused"></label><p id="hint"></p> -->
          <!-- <i></i><div aria-describedby=unclosed>
        "#,
        );
        let mut ctx = context(A11y, vec![page]);
        check(&mut ctx);
        assert!(ctx.findings.is_empty(), "{:?}", ctx.findings);
        assert_eq!(ctx.total_passed(), 6);
    }

    #[test]
    fn reports_each_unresolved_target_and_rejects_empty_references() {
        let page = make_page(
            "faq/index.html",
            r#"
          <div aria-labelledby="ok missing" aria-describedby="copy" aria-controls></div>
          <h1 id="ok"></h1><p id="copy"></p><b id="copy"></b>
          <label for="  "></label><label for="OK"></label>
          <!-- <p><i id="missing"></i></p> -->
        "#,
        );
        let mut ctx = context(A11y, vec![page]);
        check(&mut ctx);
        assert_eq!(ctx.total_passed(), 1);
        assert_eq!(ctx.total_errors(), 5);
        let rules: Vec<_> = ctx.findings.iter().map(|f| f.rule).collect();
        assert_eq!(
            rules,
            [
                "a11y.missing-target",
                "a11y.ambiguous-target",
                "a11y.empty-reference",
                "a11y.empty-reference",
                "a11y.missing-target"
            ]
        );
        assert!(ctx.findings[0].message.contains("aria-labelledby"));
        assert!(ctx.findings[0].message.contains("missing"));
    }

    #[test]
    fn labels_require_one_labelable_target_but_aria_can_name_plain_text() {
        let page = make_page(
            "index.html",
            r#"
          <label for="title"></label><span id="title"></span>
          <label for="secret"></label><input id="secret" type="HIDDEN">
          <label for="secret title"></label>
          <label for="email"></label><input type="email" id="email" aria-labelledby="title">
          <label for="picker"></label><date-picker id="picker"></date-picker>
          <label for="button"></label><button id="button"></button>
        "#,
        );
        let mut ctx = context(A11y, vec![page]);
        check(&mut ctx);
        assert_eq!(ctx.total_passed(), 4);
        assert_eq!(ctx.total_errors(), 3);
        assert_eq!(ctx.findings[0].rule, "a11y.label-control");
        assert_eq!(ctx.findings[1].rule, "a11y.label-control");
        assert_eq!(ctx.findings[2].rule, "a11y.missing-target");
    }
}
