<script>
  let { site } = $props();
  const copy = $derived(site.copy.components);
</script>
{#snippet diagram(src, title, caption)}
  <div>
    <a href={src}>
      <img class="diagram" {src} alt="{copy.openDiagram} «{title}»" width="1024" height="1536" loading="lazy" decoding="async" />
    </a>
    <details class="details-body">
      <summary>{copy.diagramText} «{title}»</summary>
      <div class="reading-part details-body">{@render caption()}</div>
    </details>
  </div>
{/snippet}

{#snippet steps()}
  <ol class="reading-part">
    <li><strong>{copy.sensation}</strong> {copy.sensationQuestion}</li>
    <li><strong>{copy.feeling}</strong> {copy.feelingQuestion}</li>
    <li><strong>{copy.role}</strong> {copy.roleQuestion}</li>
    <li><strong>{copy.choice}</strong> {copy.choiceQuestion}</li>
    <li><strong>{copy.observation}</strong> {copy.observationQuestion}</li>
  </ol>
{/snippet}

{#snippet example()}
  <p>{copy.example}</p>
  <p><strong>{copy.automatic}</strong> {copy.automaticExample}</p>
  <p><strong>{copy.pause}</strong> {copy.pauseExample}</p>
  <p><strong>{copy.diary}</strong> {copy.diaryExample}</p>
{/snippet}

<section id="infographics" class="details-body" aria-labelledby="infographics-title">
  <header class="detail-header">
    <h2 id="infographics-title">{copy.infographicsTitle}</h2>
    <p class="section-note">{copy.infographicsIntro}</p>
  </header>
  <div class="hub-grid details-body">
    {@render diagram('/assets/kak-zametit-reaktsiyu-1024.avif', copy.reactionDiagram, steps)}
    {@render diagram('/assets/ot-oshchushcheniya-k-vyboru-1024.avif', copy.choiceDiagram, example)}
  </div>
</section>
