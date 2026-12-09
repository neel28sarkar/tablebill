<script lang="ts">
  // "?" panel: what this screen does, with "Show me" for each part.
  import { SCREEN_HELP } from '../help/content';
  import { go } from '../lib/app.svelte';
  import Icon from './Icon.svelte';

  let {
    screen,
    onclose,
    onshow,
    ontour,
  }: { screen: string; onclose: () => void; onshow: (target: string) => void; ontour: () => void } = $props();
  const h = $derived(SCREEN_HELP[screen] || SCREEN_HELP.floor);
</script>

<svelte:window onkeydown={(e) => e.key === 'Escape' && onclose()} />

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="scrim" onclick={onclose}></div>
<aside class="panel" aria-label="Help">
  <header class="row">
    <Icon name="info" size={20} />
    <h2 class="grow">{h.title}</h2>
    <button class="btn ghost icon" title="Close help" onclick={onclose}><Icon name="close" /></button>
  </header>
  <p class="muted">{h.intro}</p>
  <div class="items">
    {#each h.items as it}
      <div class="it">
        <div class="row"><b class="grow">{it.label}</b>
          {#if it.target}<button class="btn ghost small" title="Point to it on the screen" onclick={() => onshow(it.target!)}>Show me</button>{/if}
        </div>
        <p class="small">{it.text}</p>
      </div>
    {/each}
  </div>
  <div class="foot stack">
    <button class="btn" onclick={ontour}><Icon name="chevron" />Take the guided tour</button>
    <button class="btn" onclick={() => { onclose(); go('/help'); }}><Icon name="menu" />Open the full user guide</button>
  </div>
</aside>

<style>
  .scrim {
    position: fixed;
    inset: 0;
    z-index: 60;
    background: rgba(0, 0, 0, 0.18);
    animation: fade 0.15s;
  }
  .panel {
    position: fixed;
    top: 0;
    right: 0;
    bottom: 0;
    width: min(380px, 100vw);
    z-index: 61;
    background: var(--surface);
    box-shadow: var(--shadow-dialog);
    padding: 18px 20px;
    overflow: auto;
    display: flex;
    flex-direction: column;
    gap: 10px;
    animation: slide-left 0.2s ease-out;
  }
  @keyframes slide-left {
    from {
      transform: translateX(30px);
      opacity: 0;
    }
  }
  .it {
    padding: 10px 0;
    border-top: 1px solid var(--border);
  }
  .it p {
    margin: 4px 0 0;
    color: var(--text-2);
  }
  .small.btn {
    min-height: 26px;
    padding: 0 10px;
    font-size: 0.85em;
  }
  .foot {
    margin-top: auto;
    padding-top: 12px;
    gap: 8px;
  }
</style>
