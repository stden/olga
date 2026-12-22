#[derive(Clone, Copy, PartialEq, Eq, Debug, serde::Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum PageKind {
    Start,
    Courses,
    Course,
    Lessons,
    Lesson,
    Initiations,
    Initiation,
    Practices,
    Practice,
    Articles,
    Article,
    #[serde(rename = "test-sistemy-tela")]
    Quiz,
    About,
    Faq,
    Contact,
}

pub fn section(kind: PageKind) -> &'static str {
    match kind {
        PageKind::Start => "start",
        PageKind::Courses | PageKind::Course => "courses",
        PageKind::Lesson | PageKind::Lessons => "lessons",
        PageKind::Initiations | PageKind::Initiation => "initiations",
        PageKind::Practices | PageKind::Practice => "practices",
        PageKind::Articles | PageKind::Article => "articles",
        PageKind::Quiz => "test-sistemy-tela",
        PageKind::About => "about",
        PageKind::Faq => "faq",
        PageKind::Contact => "contact",
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Slug<'a>(&'a str);

#[derive(Clone, Copy, Debug)]
pub enum Route<'a> {
    Start,
    Courses,
    Course(Slug<'a>),
    Lessons,
    Lesson(Slug<'a>),
    Initiations,
    Initiation(Slug<'a>),
    Practices,
    Practice(Slug<'a>),
    Articles,
    Article(Slug<'a>),
    Quiz,
    About,
    Faq,
    Contact,
}

pub fn resolve(kind: PageKind, slug: Option<Slug<'_>>) -> Option<Route<'_>> {
    Some(match kind {
        PageKind::Start => Route::Start,
        PageKind::Courses => Route::Courses,
        PageKind::Course => Route::Course(slug?),
        PageKind::Lessons => Route::Lessons,
        PageKind::Lesson => Route::Lesson(slug?),
        PageKind::Initiations => Route::Initiations,
        PageKind::Initiation => Route::Initiation(slug?),
        PageKind::Practices => Route::Practices,
        PageKind::Practice => Route::Practice(slug?),
        PageKind::Articles => Route::Articles,
        PageKind::Article => Route::Article(slug?),
        PageKind::Quiz => Route::Quiz,
        PageKind::About => Route::About,
        PageKind::Faq => Route::Faq,
        PageKind::Contact => Route::Contact,
    })
}

pub fn canonical_path(route: Route<'_>) -> String {
    let root = match route {
        Route::Start => PageKind::Start,
        Route::Courses | Route::Course(_) => PageKind::Courses,
        Route::Lessons | Route::Lesson(_) => PageKind::Lessons,
        Route::Initiations | Route::Initiation(_) => PageKind::Initiations,
        Route::Practices | Route::Practice(_) => PageKind::Practices,
        Route::Articles | Route::Article(_) => PageKind::Articles,
        Route::Quiz => PageKind::Quiz,
        Route::About => PageKind::About,
        Route::Faq => PageKind::Faq,
        Route::Contact => PageKind::Contact,
    };
    let mut path = String::from(section(root));
    if let Route::Course(slug)
    | Route::Lesson(slug)
    | Route::Initiation(slug)
    | Route::Practice(slug)
    | Route::Article(slug) = route
    {
        path.push('/');
        path.push_str(slug.0);
    }
    path
}
