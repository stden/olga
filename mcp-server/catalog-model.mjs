const TOKEN_SPLIT_RE = /[\s,.;:!?/\\()«»"']+/;

export function tokenizeText(text) {
  return text.split(TOKEN_SPLIT_RE).filter(Boolean);
}

function countByCourse(items) {
  const counts = new Map();
  for (const { courseSlug } of items) {
    if (courseSlug) counts.set(courseSlug, (counts.get(courseSlug) ?? 0) + 1);
  }
  return counts;
}

export function projectRelatedInitiation({ id, htmlId, slug, title, meta, courseSlug, pageUrl }) {
  return { id, htmlId, slug, title, meta, courseSlug, pageUrl };
}

// Both catalog sources supply fresh lessons and the same two ordered initiation groups.
export function linkCatalog(courseRows, lessons, initiations, origin) {
  const allInitiations = [...initiations.course, ...initiations.space];
  const byLesson = Map.groupBy(allInitiations.filter((item) => item.lessonSlug), (item) => item.lessonSlug);
  for (const lesson of lessons) {
    lesson.relatedInitiations = byLesson.get(lesson.slug)?.map(projectRelatedInitiation) ?? [];
  }

  const lessonCounts = countByCourse(lessons);
  const initiationCounts = countByCourse(allInitiations);
  const courses = courseRows.map((course) => ({
    slug: course.slug,
    title: course.title,
    subtitle: course.subtitle,
    summary: course.summary,
    format: course.format,
    paymentNote: course.paymentNote,
    telegramUrl: course.telegramUrl,
    url: `${origin}/courses/${course.slug}/`,
    lessonCount: lessonCounts.get(course.slug) ?? 0,
    initiationCount: initiationCounts.get(course.slug) ?? 0,
  }));
  return { courses, lessons, initiations };
}
