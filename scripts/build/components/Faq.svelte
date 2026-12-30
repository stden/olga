<script>
  let { items, heading, id, open = false } = $props();
</script>
{#snippet cards()}{#each items as item, i}{i ? '\n          ' : ''}<details class="lesson-details" {open}>
            <summary>{item.question}</summary>
            <div class="details-body"><p>{item.answer}</p></div>
          </details>{/each}{/snippet}
{#if open}{@render cards()}{:else if items?.length}<section class="related-box" {id}>
          <h2>{heading}</h2>
          <div class="faq-list">
            {@render cards()}
          </div>
        </section>{/if}
