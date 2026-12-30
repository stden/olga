<script>
  import HubCard from './HubCard.svelte';
  import GuideOffer from './GuideOffer.svelte';
  import Infographics from './Infographics.svelte';
  import Zoom from './Zoom.svelte';
  import Timer from './Timer.svelte';

  let { site, page } = $props();
  const copy = $derived(site.copy.components);
  const kind = $derived(page.kind);
  const { catalog, extraCourseLessons, allInitiations } = $derived(site);
  const hub = $derived({
    courses: {
      title: copy.coursesTitle,
      badge: copy.coursesBadge,
      items: catalog.courses,
    },
    lessons: {
      title: copy.lessonsTitle,
      badge: `${copy.lessonsBadge} — ${catalog.lessons.length + extraCourseLessons.length}`,
    },
    articles: {
      title: copy.articlesTitle,
      badge: copy.articlesBadge,
      items: site.articles,
    },
    initiations: {
      title: copy.initiationsTitle,
      badge: `${allInitiations.length} ${copy.initiationsCount}`,
      items: allInitiations,
    },
    practices: {
      title: copy.practicesTitle,
      badge: `${catalog.dailyPractices.length} ${copy.practicesCount}`,
      items: catalog.dailyPractices,
    },
  }[kind]);
</script>{#snippet lessonGroup(id, slug, label, lessons)}<section class="details-body" {id}>
        <h2>{copy.course} <a href="/courses/{slug}/">«{label}»</a></h2>
        <div class="hub-grid">
          {#each lessons as item, i}{i ? '\n        ' : ''}<HubCard {site} {kind} {item} />{/each}
        </div>
      </section>{/snippet}<header class="detail-header">
        <div class="detail-meta"><span class="lesson-badge">{hub.badge}</span></div>
        <h1>{hub.title}</h1>{#if kind === 'courses'}
        <p class="section-note">{catalog.contact.text}</p>{:else if kind === 'lessons'}
        <p class="section-note">{copy.goToCourse} <a href="#body-lessons">«{copy.bodyShort}»</a> {copy.or} <a href="#relationships-lessons">«{copy.relationshipsShort}»</a>. {copy.findLesson} <a href="/#catalog">{copy.topics}</a>. {copy.seeAlso} <a href="/articles/">{copy.articleSummaries}</a> {copy.articleIntro}</p>{:else if kind === 'articles'}
        <p class="section-note">{copy.articlesSummary}</p>
        <div class="related-links"><a href="#infographics">{copy.viewDiagrams}</a></div>{:else if kind === 'initiations'}
        <p class="section-note">{catalog.initiations.spaceIntro} {copy.initiationIntro} <a href="/#initiations">{copy.initiationLink}</a>.</p>{:else}
        <p class="section-note">{copy.practiceIntro} <a href="/#daily">{copy.practiceLink}</a>).</p>{/if}
      </header>
      {#if kind === 'lessons'}{@render lessonGroup('body-lessons', 'cherez-telo', copy.bodyShort, catalog.lessons)}
      {@render lessonGroup('relationships-lessons', 'cherez-otnosheniya', copy.relationshipsShort, extraCourseLessons)}{:else}<div class="hub-grid">{#each hub.items as item}
        <HubCard {site} {kind} {item} />{/each}
      </div>{#if kind === 'courses'}
      <Zoom {site} />{:else if kind === 'articles'}
      <Infographics {site} />{:else if kind === 'practices'}
      <GuideOffer {site} />
      <Timer {site} link />{/if}{/if}
