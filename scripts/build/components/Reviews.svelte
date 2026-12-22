<script>
  let { site, items, showCourse = false } = $props();
  const copy = $derived(site.copy.components);
</script>
{#if items.length}<section id="reviews" class={showCourse ? 'container section' : 'related-box'}>
        <h2>{copy.reviews}</h2>
        {#each items as review, i}{i ? '\n        ' : ''}<blockquote class="author-quote">
          <p>{review.body}</p>
          <footer>— {review.authorName}{#if review.createdDate} · {review.createdDate}{/if}{#if showCourse} · <a href={site.courses[review.courseSlug].url}>{site.courses[review.courseSlug].title}</a>{/if}</footer>
        </blockquote>{/each}
      </section>{/if}
