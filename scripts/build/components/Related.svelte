<script>
  let { page, site, linked, id } = $props();
  const copy = $derived(site.copy.components);
  let { course, item, guide, inline } = $derived(page.view);
  let lesson = $derived(page.kind === 'lesson');
  let practice = $derived(page.kind === 'practice');
  let heading = $derived(lesson ? copy.lessonRelated : copy.materialRelated);

  function relatedLinks() {
    const { lessons, dailyPractices } = site.catalog;
    const courseUrl = '/courses/' + course.slug + '/';
    const mainCourse = ['/courses/cherez-telo/', `${copy.course} «${site.courses['cherez-telo'].title}»`];
    const lessonLink = l => ['/lessons/' + l.slug + '/', l.badge + ': ' + l.title];
    const resolve = (slugs, items) => (slugs ?? []).map(slug => items.find(i => i.slug === slug)).filter(Boolean);
    const initiation = i => ['/initiations/' + i.slug + '/', (practice ? `${copy.initiationPrefix}: ` : '') + i.title];
    if (lesson) {
      const practices = resolve(guide?.relatedPracticeSlugs, dailyPractices)
        .map(p => ['/practices/' + p.slug + '/', `${copy.practice} ${p.number}: ${p.title}`]);
      if (inline) return [
        [courseUrl, `${copy.course} «${course.title}»`],
        ...resolve(['nastroika-rasshirennoe-soznanie'], site.allInitiations).map(initiation),
        ...practices, [mainCourse[0], `${copy.mainCourse} «${site.courses['cherez-telo'].title}»`],
      ];
      const extra = resolve(guide?.extraInitiationSlugs, site.allInitiations)
        .filter(i => !item.relatedInitiations.some(existing => existing.slug === i.slug));
      return [...item.relatedInitiations, ...extra].map(initiation)
        .concat(practices, [[courseUrl, `${copy.program} «${course.title}»`]]);
    }
    if (practice) return [
      ...resolve(guide?.relatedLessonSlugs, lessons).map(lessonLink),
      ...resolve(guide?.relatedInitiationSlugs, site.allInitiations).map(initiation),
      mainCourse,
    ];
    const extra = lessons.filter(l => l.slug !== linked?.slug &&
      site.lessonGuides[l.slug]?.extraInitiationSlugs?.includes(item.slug));
    return [[courseUrl, `${copy.course}: ${course.title}`],
      ...[linked, ...extra].filter(Boolean).map(lessonLink), ['/practices/', copy.dailyPracticesLabel]];
  }
</script>
<svelte:element this={practice ? 'div' : 'section'} class="related-box" {id}>
          <h2>{practice ? copy.whatNext : heading}</h2>
          <div class="related-links">
            {#each relatedLinks() as [href, title], i}{i ? '\n            ' : ''}<a {href}>{title}</a>{/each}
          </div>
        </svelte:element>
