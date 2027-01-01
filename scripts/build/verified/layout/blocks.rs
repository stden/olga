#[derive(Clone, Copy, PartialEq, Eq, Debug, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Block {
    Theory,
    HowTo,
    Media,
    Benefits,
    Details,
    Related,
    Faq,
    Access,
    Author,
    WhenUseful,
    Timer,
    Guide,
    Actions,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LessonSource {
    Catalog,
    Inline,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PracticeMode {
    Standard,
    Breathing,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MaterialKind {
    Lesson(LessonSource),
    Initiation,
    Practice(PracticeMode),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Content {
    Empty,
    Present,
}

#[derive(Clone, Copy)]
pub struct MaterialData {
    pub kind: MaterialKind,
    pub theory: Content,
    pub steps: Content,
    pub media: Content,
    pub benefits: Content,
    pub details: Content,
    pub faq: Content,
    pub when_useful: Content,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, serde::Serialize)]
pub struct Anchor(Block);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Entity {
    FaqPage,
    Instructions,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, serde::Serialize)]
pub struct Section {
    pub block: Block,
    pub anchor: Option<Anchor>,
    #[serde(skip)]
    pub schema: Option<Entity>,
}

pub fn include_block(block: Block, facts: MaterialData) -> bool {
    let inline = matches!(facts.kind, MaterialKind::Lesson(LessonSource::Inline));
    let content = match block {
        Block::HowTo | Block::Media if inline => Content::Empty,
        Block::Theory => facts.theory,
        Block::HowTo => facts.steps,
        Block::Media => facts.media,
        Block::Benefits => facts.benefits,
        Block::Details => facts.details,
        Block::Faq => facts.faq,
        Block::WhenUseful => facts.when_useful,
        Block::Timer => {
            return matches!(facts.kind, MaterialKind::Practice(PracticeMode::Breathing));
        }
        Block::Related | Block::Access | Block::Author | Block::Guide | Block::Actions => {
            Content::Present
        }
    };
    matches!(content, Content::Present)
}

pub fn section(block: Block, kind: MaterialKind) -> Section {
    let anchor = match (kind, block) {
        (MaterialKind::Practice(_), _) => None,
        (_, Block::Theory | Block::Benefits | Block::Related | Block::Faq | Block::Access) => {
            Some(Anchor(block))
        }
        _ => None,
    };
    let schema = match block {
        Block::Faq => Some(Entity::FaqPage),
        Block::HowTo => Some(Entity::Instructions),
        _ => None,
    };
    Section {
        block,
        anchor,
        schema,
    }
}

pub fn plan(layout: &[Block], facts: MaterialData) -> Vec<Section> {
    let mut sections = Vec::new();
    for &block in layout {
        if include_block(block, facts) {
            sections.push(section(block, facts.kind));
        }
    }
    sections
}
