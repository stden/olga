<script>
  let { site, page } = $props();
  const copy = $derived(site.copy.components);
  let { course, prev, next, inline } = $derived(page.view);
  const sections = $derived({
    lesson: [copy.lessons, 'lessons', copy.previousLesson, copy.nextLesson],
    initiation: [copy.initiations, 'initiations', copy.previousInitiation, copy.nextInitiation],
    practice: [copy.practices, 'practices', copy.previousPractice, copy.nextPractice],
  });
  let [label, section, previousLabel, nextLabel] = $derived(sections[page.kind]);
  let first = $derived({
    lesson: inline
      ? ['/courses/' + course.slug + '/', copy.backToCourse, course.title]
      : ['/lessons/', copy.backToLessons, copy.lessonList],
    initiation: ['/initiations/', copy.backToInitiations, copy.initiationList],
    practice: ['/practices/', copy.backToPractices, copy.practiceList],
  });
  let last = $derived({
    lesson: inline
      ? ['/courses/cherez-telo/', copy.nextStep, `${copy.course} «${site.courses['cherez-telo'].title}»`]
      : ['/initiations/', copy.nextSection, copy.initiationsTitle],
    initiation: ['/practices/', copy.nextSection, copy.dailyPractices],
    practice: ['/courses/cherez-telo/', copy.mainCourseLink, site.courses['cherez-telo'].title],
  });
  function destination(item, direction, fallback) {
    return item ? ['/' + section + '/' + item.slug + '/', direction, item.title] : fallback;
  }
</script>
{#snippet link([url, caption, title])}<a class="detail-nav-link" href={url}><span>{caption}</span><strong>{title}</strong></a>{/snippet}
<nav class="detail-nav" aria-label="{copy.navigation} {label}">
        {@render link(destination(prev, previousLabel, first[page.kind]))}
        {@render link(destination(next, nextLabel, last[page.kind]))}
      </nav>
