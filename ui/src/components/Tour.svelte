<script lang="ts">
  // Guided tour: dims the screen, lights up one thing at a time and explains it.
  import { tick } from 'svelte';
  import { go } from '../lib/app.svelte';
  import type { TourStep } from '../help/content';

  let { steps, onclose }: { steps: TourStep[]; onclose: () => void } = $props();
  let i = $state(0);
  let rect = $state<DOMRect | null>(null);
  let card = $state<HTMLDivElement>();
  let pos = $state('');

  async function show() {
    const s = steps[i];
    if (s.route !== undefined && !matches(s.route)) {
      go(s.route);
      await new Promise((r) => setTimeout(r, 350));
    }
    await tick();
    let el: Element | null = null;
    for (let tries = 0; s.target && !el && tries < 10; tries++) {
      el = document.querySelector(s.target);
      if (!el) await new Promise((r) => setTimeout(r, 120));
    }
    if (el) {
      el.scrollIntoView({ block: 'nearest', behavior: 'smooth' });
      await new Promise((r) => setTimeout(r, 150));
      rect = el.getBoundingClientRect();
    } else {
      rect = null;
    }
    await tick();
    place();
  }
  function matches(route: string) {
    const h = location.hash.replace(/^#/, '') || '/';
    return h === route || (route === '/' && (h === '' || h === '/'));
  }
  function place() {
    const w = card?.offsetWidth ?? 320;
    const h = card?.offsetHeight ?? 160;
    if (!rect) {
      pos = `left:${(innerWidth - w) / 2}px;top:${(innerHeight - h) / 2}px`;
      return;
    }
    let top = rect.bottom + 14;
    if (top + h > innerHeight - 10) top = rect.top - h - 14;
    if (top < 10) top = Math.min(innerHeight - h - 10, rect.top + 10);
    let left = Math.min(Math.max(10, rect.left + rect.width / 2 - w / 2), innerWidth - w - 10);
    pos = `left:${left}px;top:${top}px`;
  }
  $effect(() => {
    i;
    show();
  });
  function next() {
    if (i < steps.length - 1) i++;
    else onclose();
  }
  function key(e: KeyboardEvent) {
    if (e.key === 'Escape') onclose();
    if (e.key === 'ArrowRight' || e.key === 'Enter') next();
    if (e.key === 'ArrowLeft' && i > 0) i--;
  }
</script>

<svelte:window onkeydown={key} onresize={show} />

<div class="tour">
  {#if rect}
    <div
      class="spot"
      style="left:{rect.left - 6}px;top:{rect.top - 6}px;width:{rect.width + 12}px;height:{rect.height + 12}px"
    ></div>
  {:else}
    <div class="dim"></div>
  {/if}
  <div class="tcard" bind:this={card} style={pos} role="dialog" aria-label={steps[i].title}>
    <div class="small muted">Step {i + 1} of {steps.length}</div>
    <h3>{steps[i].title}</h3>
    <p>{steps[i].text}</p>
    <div class="row">
      <button class="btn ghost" onclick={onclose}>Skip tour</button>
      <span class="spacer"></span>
      {#if i > 0}<button class="btn" onclick={() => i--}>Back</button>{/if}
      <button class="btn primary" onclick={next}>{i === steps.length - 1 ? 'Finish' : 'Next'}</button>
    </div>
  </div>
</div>

<style>
  .tour {
    position: fixed;
    inset: 0;
    z-index: 90;
  }
  .dim {
    position: absolute;
    inset: 0;
    background: rgba(0, 0, 0, 0.45);
  }
  .spot {
    position: absolute;
    border-radius: 10px;
    box-shadow: 0 0 0 4px var(--accent), 0 0 0 9999px rgba(0, 0, 0, 0.45);
    transition: all 0.25s ease;
    pointer-events: none;
  }
  .tcard {
    position: absolute;
    width: min(340px, calc(100vw - 20px));
    background: var(--surface);
    border-radius: var(--r-xl);
    box-shadow: var(--shadow-dialog);
    padding: 16px 18px 14px;
    animation: pop 0.2s ease-out;
    transition: left 0.25s, top 0.25s;
  }
  .tcard h3 {
    margin: 4px 0 6px;
  }
</style>
