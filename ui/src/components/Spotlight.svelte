<script lang="ts">
  // Briefly rings one thing on the screen ("Show me" in the help panel).
  let { target, ondone }: { target: string; ondone: () => void } = $props();
  let rect = $state<DOMRect | null>(null);
  $effect(() => {
    const el = document.querySelector(target);
    if (!el) {
      ondone();
      return;
    }
    el.scrollIntoView({ block: 'nearest', behavior: 'smooth' });
    const t1 = setTimeout(() => (rect = el.getBoundingClientRect()), 200);
    const t2 = setTimeout(ondone, 2600);
    return () => {
      clearTimeout(t1);
      clearTimeout(t2);
    };
  });
</script>

{#if rect}
  <div class="ring" style="left:{rect.left - 6}px;top:{rect.top - 6}px;width:{rect.width + 12}px;height:{rect.height + 12}px"></div>
{/if}

<style>
  .ring {
    position: fixed;
    z-index: 95;
    border-radius: 10px;
    border: 3px solid var(--accent);
    box-shadow: 0 0 0 6px var(--accent);
    box-shadow: 0 0 0 6px color-mix(in srgb, var(--accent) 30%, transparent);
    pointer-events: none;
    animation: pulse 0.8s ease-in-out 3;
  }
  @keyframes pulse {
    50% {
      transform: scale(1.04);
      opacity: 0.6;
    }
  }
</style>
