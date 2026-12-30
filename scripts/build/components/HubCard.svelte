<script>
  import InitiationCover from './InitiationCover.svelte';

  let { site, kind, item } = $props();
  const copy = $derived(site.copy.components);
  const space = $derived(item.group === 'space');
  const category = $derived(kind === 'lessons' ? item.category ?? 'mind' : space ? 'mind' : '');
  const badge = $derived({
    courses: item.subtitle,
    lessons: item.badge,
    articles: item.topic,
    initiations: space ? copy.space : copy.initiation,
    practices: `${copy.practice} ${item.number}`,
  }[kind]);
  const summary = $derived(item.summary ?? item.answerFirst ?? item.meta ?? item.description);
  const action = $derived({
    courses: copy.viewCourse,
    lessons: copy.openLesson,
    articles: copy.readArticle,
  }[kind] ?? copy.readMore);
</script><a class="hub-card" href="/{kind}/{item.slug}/">
          {#if kind === 'lessons'}
          <picture>
            <source media="(min-width: 468px) and (max-width: 680px)" srcset="/assets/lesson-{item.slug}-640.avif" />
            <img class="cover" src="/assets/lesson-{item.slug}-384.avif" alt="" width="384" height="192" loading="lazy" decoding="async" />
          </picture>
          {:else if kind === 'articles'}<img class="reading-cover" src={item.image} alt="" width="720" height={item.imageHeight} decoding="async" />{:else if kind === 'initiations' && item.image}<InitiationCover {item} thumbnail />{/if}
          <span class="lesson-badge{category ? ' badge-' + category : ''}">{badge}</span>
          {#if kind === 'lessons'}<h3>{item.title}</h3>{:else}<h2>{item.title}</h2>{/if}
          <p>{summary}</p>
          <p class="card-page-link"><span>{action} →</span></p>
        </a>
