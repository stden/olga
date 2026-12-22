<script>
  import AuthorBox from './AuthorBox.svelte';
  import Faq from './Faq.svelte';
  import Reviews from './Reviews.svelte';
  import Zoom from './Zoom.svelte';

  let { site, page } = $props();
  const copy = $derived(site.copy.components);
  const { course, lessons, initiations, reviews, faq } = $derived(page.view);
  const relationships = $derived(course.slug === 'cherez-otnosheniya');
  const extras = $derived(site.courseExtras[course.slug]);
  const river = $derived(relationships && extras?.riverOfLife);
  const additional = $derived(relationships ? extras?.initiations : null);
</script>{#snippet bullets(items)}{#each items ?? [] as item}
            <li>{item}</li>{/each}{/snippet}{#snippet initiationLinks()}{#each initiations as item}
            <a href="/initiations/{item.slug}/">{item.title}</a>{/each}{/snippet}<article class="detail-card">
        <header class="detail-header">
          <div class="detail-meta"><span class="lesson-badge">{course.subtitle}</span></div>
          <h1>{course.title}</h1>
          <p class="card-summary">{course.summary}</p>
        </header>
        <p>{course.format}</p>
        <p class="card-summary">{course.paymentNote}</p>
        {#if lessons.length}<svelte:element this={relationships ? 'section' : 'div'} class="related-box">
          <h2>{#if relationships}{copy.programLessons} ({lessons.length} {copy.countLessons}){:else}{copy.programBlocks} ({lessons.length}){/if}</h2>
          <div class="related-links">{#each lessons as lesson}
            <a href="/lessons/{lesson.slug}/">{lesson.badge}: {lesson.title}</a>{/each}
          </div>
        </svelte:element>{:else if course.slug === 'koridor-solntsestoyaniya' && extras}<section class="related-box">
          <h2>{copy.intensiveContents} «{course.title}»</h2>
          <ul class="bullet-list">{@render bullets(extras.items)}
          </ul>
          <div class="related-links">
            <a href="/courses/cherez-telo/">{copy.course} «{site.courses['cherez-telo'].title}»</a>
            <a href="/courses/cherez-otnosheniya/">{copy.course} «{site.courses['cherez-otnosheniya'].title}»</a>
            <a href="/practices/">{site.catalog.dailyPractices.length} {copy.practicesCount}</a>
          </div>
        </section>{/if}
        {#if river}<section class="related-box">
          <h2>{river.title}</h2>
          <p class="card-summary">{river.summary}</p>
          <ul class="bullet-list">{@render bullets(river.stages)}{@render bullets(river.tools)}
          </ul>
        </section>{/if}
        {#if additional?.length}<section class="related-box">
          <h2>{copy.courseInitiations} ({additional.length} {copy.countPractices})</h2>
          <ul class="bullet-list">{#each additional as item}
            <li><strong>{copy.lesson} {item.lessonNumber} · «{item.name}»:</strong> {item.summary}{#if item.pageSlug} (<a href="/initiations/{item.pageSlug}/">{copy.explanation}</a>){/if}</li>{/each}
          </ul>
          <div class="related-links">{@render initiationLinks()}
            <a href="/lessons/{site.lessonsByHtmlId['rastvorenie-programm'].slug}/">{copy.bonusConnection}</a>
            <a href="/courses/cherez-telo/">{copy.mainCourse} «{site.courses['cherez-telo'].title}»</a>
          </div>
        </section>{:else if initiations.length}<div class="related-box">
          <h2>{copy.initiationsInCourse} ({initiations.length})</h2>
          <div class="related-links">{@render initiationLinks()}
          </div>
        </div>{/if}
        <Faq items={faq} heading={copy.intensiveFaq} id="faq" />
        <Zoom {site} />
        <Reviews {site} items={reviews} />
        <AuthorBox {site} />
        <div class="detail-actions">
          <a class="btn btn-primary" href={course.telegramUrl} target="_blank" rel="noopener noreferrer">{site.catalog.contact.ctaLabel}</a>
          <a class="btn btn-secondary" href="/courses/">{copy.allCourses}</a>
        </div>
      </article>
