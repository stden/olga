<script>
  let { site } = $props();
  const copy = $derived(site.copy.components);
</script>
<aside class="related-box">
          <h2>{copy.aboutAuthor}</h2>
          <p>{copy.materialAuthor} <a href="/about/">{site.copy.author.instrumental}</a>{#if site.authorProfile.jobTitle} ({site.authorProfile.jobTitle}){/if}. {copy.updatedAt} {site.date}. {site.disclaimer}</p>
          <div class="related-links">
            <a href="/about/">{copy.aboutMethods}</a>
            <a href="/contact/">{copy.telegramContact} {site.catalog.contact.telegramHandle}</a>
          </div>
        </aside>
