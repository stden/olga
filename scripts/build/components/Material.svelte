<script>
  import AuthorBox from './AuthorBox.svelte';
  import Faq from './Faq.svelte';
  import GuideOffer from './GuideOffer.svelte';
  import InitiationCover from './InitiationCover.svelte';
  import MaterialNav from './MaterialNav.svelte';
  import Related from './Related.svelte';
  import Timer from './Timer.svelte';

  let { site, page } = $props();
  const copy = $derived(site.copy.components);
  let { item, guide, heading, lead, course, inline, group, howTo, access, paragraphs, intro } = $derived(page.view);
  let lesson = $derived(page.kind === 'lesson');
  let practice = $derived(page.kind === 'practice');
  let linked = $derived(item.lessonSlug && site.catalog.lessons.find(l => l.slug === item.lessonSlug || l.htmlId === item.lessonSlug));
  let theoryTitle = $derived(lesson ? copy.lessonOverview : practice ? copy.practiceOverview : copy.initiationOverview);
  let category = $derived(lesson ? item.category ?? 'mind' : undefined);
  let blocks = $derived(page.blocks);
  let anchors = $derived({
    theory: lesson ? copy.lessonTheory : copy.practiceTheory,
    benefits: copy.benefits,
    related: copy.related,
    faq: site.pages.faq.breadcrumb,
    access: copy.signup,
  });
  let faqTitles = $derived({ lesson: copy.lessonFaq, initiation: copy.initiationFaq, practice: copy.practiceFaq });
  let asset = $derived(guide?.media);
  let video = $derived(asset?.kind === 'video');
  let mediaTitle = $derived(asset?.title || (video ? copy.video : copy.audio));

  const sections = {
    theory, howTo: steps, media, benefits, details, related, faq,
    access: signup, author, whenUseful, timer: breathing, guide: offer, actions,
  };
</script>
{#snippet overview()}{#if practice}<div class="detail-meta"><span class="lesson-badge">{copy.dailyPractice} · {item.number}</span></div>{:else}<div class="detail-meta">
            {#if lesson}<span class="lesson-badge badge-{category}">{item.badge}</span>{#if item.tags}
            <div class="tag-row">{#each item.tags as tag}<span class="tag">{tag}</span>{/each}</div>{/if}{:else}<a class="lesson-badge" href="/initiations/">{group}</a>
            {#if linked}<a class="lesson-badge" href="/lessons/{linked.slug}/">{item.meta}</a>{:else}<span class="lesson-badge">{item.meta}</span>{/if}{/if}
          </div>{/if}{/snippet}
{#snippet theory(id)}{#if paragraphs?.length}<section class="details-body" {id}>
          <h2>{theoryTitle}</h2>
          {#each paragraphs as paragraph, i}{i ? '\n          ' : ''}<p>{paragraph}</p>{/each}
        </section>{:else}<p {id}>{intro}</p>{/if}{/snippet}
{#snippet bullets(title, items, id)}<section class="related-box" {id}>
          <h2>{title}</h2>
          <ul class="bullet-list">
            {#each items ?? [] as text, i}{i ? '\n            ' : ''}<li>{text}</li>{/each}
          </ul>
        </section>{/snippet}
{#snippet steps()}<section class="details-body">
          <h2>{practice ? copy.steps : howTo.name}</h2>{#if howTo.description}
          <p class="card-summary">{howTo.description}</p>{/if}
          <ol class="bullet-list">
            {#each howTo.steps as step, i}{i ? '\n            ' : ''}<li><strong>{step.name}:</strong> {step.text}</li>{/each}
          </ol>
        </section>{/snippet}
{#snippet media()}<figure class="related-box" data-lazy-media data-media-kind={video ? 'video' : 'audio'} data-media-src={asset.src} data-media-title={mediaTitle} data-media-poster={video && asset.poster || undefined}>
          <figcaption><strong>{mediaTitle}</strong></figcaption>
          <button class="btn btn-secondary" type="button" data-lazy-media-play>{video ? copy.loadVideo : copy.loadAudio}</button>
        </figure>{/snippet}
{#snippet details()}<div class="details-body">
          <h2>{item.detailsTitle || copy.details}</h2>
          <ul>
            {#each item.details ?? [] as detail, i}{i ? '\n            ' : ''}<li>{detail}</li>{/each}
          </ul>
        </div>{/snippet}
{#snippet signup(id)}<section class="related-box" {id}>
          <h2>{lesson ? copy.lessonSignup : copy.initiationSignup}</h2>
          <p class="card-summary">{lesson ? course.paymentNote : copy.signupNote}</p>
          <div class="detail-actions">
            <a class="btn btn-primary" href={access} target="_blank" rel="noopener noreferrer">{lesson ? copy.courseAccess : copy.initiationAccess}</a>
          </div>
        </section>{/snippet}
{#snippet actions()}<div class="detail-actions">
          <a class="btn btn-primary" href="/courses/cherez-telo/">{copy.courseProgram}</a>
          <a class="btn btn-secondary" href="/practices/">{copy.allPractices}</a>
        </div>{/snippet}
{#snippet benefits(id)}{@render bullets(anchors.benefits, guide.benefits, id)}{/snippet}
{#snippet related(id)}<Related {site} {page} {linked} {id} />{/snippet}
{#snippet faq(id)}<Faq items={guide.faq} heading="{site.pages.faq.breadcrumb} {faqTitles[page.kind]}" {id} />{/snippet}
{#snippet author()}<AuthorBox {site} />{/snippet}
{#snippet whenUseful()}{@render bullets(practice ? copy.practiceWhenUseful : copy.initiationWhenUseful, guide.whenUseful)}{/snippet}
{#snippet breathing()}<Timer {site} />{/snippet}
{#snippet offer()}<GuideOffer {site} />{/snippet}
<article class="detail-card" id={practice || inline ? undefined : page.kind} data-category={category}>
        <header class="detail-header" id={practice ? undefined : 'overview'}>
          {@render overview()}
          <h1>{heading}</h1>{#if page.kind === 'initiation' && item.image}
          <InitiationCover {item} />{/if}
          <p class="card-summary">{lead}</p>
        </header>{#if !practice}
        <nav class="related-links" aria-label={copy.contents}>
          <a href="#overview">{copy.overview}</a>{#each blocks as { anchor }}{#if anchor}
          <a href="#{anchor}">{anchors[anchor]}</a>{/if}{/each}
        </nav>{/if}{#each blocks as { block, anchor }}
        {@render sections[block](anchor)}{/each}
      </article>
      <MaterialNav {site} {page} />
