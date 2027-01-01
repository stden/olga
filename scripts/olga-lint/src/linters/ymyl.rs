use crate::model::{Category, LintContext};

const FORBIDDEN_MEDICAL_CLAIMS: &[&str] = &[
    "вылечит депресси",
    "вылечит рак",
    "вылечивает",
    "излечит ",
    "излечивает",
    "лечит рак",
    "исцеление от рака",
    "исцелит от рака",
    "лечение онкологии",
    "гарантированное исцеление",
    "заменяет врача",
    "отменяет лекарств",
];

const DISCLAIMER_MARKERS: &[&str] = &[
    "не заменяет медицинск",
    "не заменяют медицинск",
    "не заменяет врачебн",
    "не заменяют врачебн",
    "не является медицинск",
    "противопоказан",
];

pub fn check(ctx: &mut LintContext) {
    let mut found_disclaimer = false;

    for i in 0..ctx.pages.len() {
        let rel = ctx.pages[i].rel_path.clone();
        let text_lower = ctx.pages[i].doc.full_text_lower.clone();

        if DISCLAIMER_MARKERS.iter().any(|m| text_lower.contains(m)) {
            found_disclaimer = true;
        }

        let mut claim_violation = false;
        for &pattern in FORBIDDEN_MEDICAL_CLAIMS {
            if text_lower.contains(pattern) {
                claim_violation = true;
                ctx.error(
                    Category::Ymyl,
                    "ymyl.forbidden-medical-claim",
                    &rel,
                    format!("Обнаружена рискованная медицинская формулировка «{pattern}» — замените на безопасную («помогает гармонизировать», «способствует снятию напряжения»)."),
                );
            }
        }
        if !claim_violation {
            ctx.pass(Category::Ymyl);
        }
    }

    if found_disclaimer {
        ctx.pass(Category::Ymyl);
    } else {
        ctx.warn(
            Category::Ymyl,
            "ymyl.missing-disclaimer",
            "index.html",
            "Отсутствует явный YMYL-дисклеймер о том, что телесные практики носят образовательный характер и не заменяют консультацию врача.",
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::linters::make_page;
    use crate::test_support::context;

    #[test]
    fn detects_forbidden_claims_and_disclaimer_presence() {
        let mut ctx_bad = context(
            Category::Ymyl,
            vec![make_page(
                "index.html",
                "<body><p>Курс заменяет врача и отменяет лекарства.</p></body>",
            )],
        );
        check(&mut ctx_bad);
        assert_eq!(ctx_bad.total_errors(), 2);
        assert_eq!(ctx_bad.total_warnings(), 1);

        let mut ctx_ok = context(
            Category::Ymyl,
            vec![make_page(
                "index.html",
                "<body><p>Спокойная практика не заменяет медицинскую помощь.</p></body>",
            )],
        );
        check(&mut ctx_ok);
        assert_eq!(ctx_ok.total_errors(), 0);
        assert_eq!(ctx_ok.total_warnings(), 0);
    }
}
