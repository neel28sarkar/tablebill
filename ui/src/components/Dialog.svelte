<script lang="ts">
  import type { Snippet } from 'svelte';
  let {
    title = '',
    wide = false,
    onclose,
    children,
    footer,
  }: { title?: string; wide?: boolean; onclose?: () => void; children: Snippet; footer?: Snippet } = $props();

  function key(e: KeyboardEvent) {
    if (e.key === 'Escape' && onclose) onclose();
  }
</script>

<svelte:window onkeydown={key} />

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="overlay" onclick={(e) => e.target === e.currentTarget && onclose?.()}>
  <div class="dialog" class:wide role="dialog" aria-modal="true" aria-label={title}>
    {#if title}
      <header><h2>{title}</h2></header>
    {/if}
    <div class="body">{@render children()}</div>
    {#if footer}
      <footer>{@render footer()}</footer>
    {/if}
  </div>
</div>
