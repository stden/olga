<script>
  let { site, article } = $props();
  const copy = $derived(site.copy.components);
</script><article class="detail-card">
        <header class="detail-header">
          <div class="detail-meta"><span class="lesson-badge">{article.topic}</span></div>
          <h1>{article.title}</h1>
          <p>{copy.articleByline} <a href="/about/">{site.copy.author.genitive}</a> «{copy.bodyShort}» {copy.and} «{copy.relationshipsShort}»</p>
          <img class="reading-cover" src={article.image} alt="" width="720" height={article.imageHeight} decoding="async" />
          <p class="card-summary">{article.lead}</p>
        </header>
        {#each article.sections as section}
        <section class="reading-part">
          <h2>{section.title}</h2>
          {#each section.paragraphs as paragraph}<p>{paragraph}</p>{/each}
        </section>{/each}
        <section class="related-box">
          <h2>{article.exercise.title}</h2>
          <p>{article.exercise.text}</p>
        </section>
        <section class="details-body">
          <h2>{copy.relatedLessons}</h2>
          <ul class="bullet-list">
            {#each article.links as link}<li><a href={link.url}>{link.title}</a></li>{/each}
          </ul>
        </section>
        <nav class="related-box" aria-label={copy.otherArticles}>
          <h2>{copy.readNext}</h2>
          {#each site.articles as other}{#if article.slug !== other.slug}
          <a href="/articles/{other.slug}/">{other.title}</a>{/if}{/each}
        </nav>
      </article>
