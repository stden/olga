#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PruneDecision {
    Keep,
    KeepEdited,
    Remove,
}

pub fn managed_section(section: &str) -> bool {
    matches!(
        section,
        "courses" | "lessons" | "initiations" | "practices" | "articles"
    )
}

pub fn prune_safe(section: &str, old: Option<&str>, new: Option<&str>, sha: &str) -> PruneDecision {
    if new.is_some() || !managed_section(section) {
        return PruneDecision::Keep;
    }
    match old {
        Some(expected) if expected == sha => PruneDecision::Remove,
        Some(_) => PruneDecision::KeepEdited,
        None => PruneDecision::Keep,
    }
}
