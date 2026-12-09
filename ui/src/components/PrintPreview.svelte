<script lang="ts">
  // The slip on screen, at the paper's real proportions, before it prints.
  import Dialog from './Dialog.svelte';
  import Receipt from './Receipt.svelte';
  import Icon from './Icon.svelte';
  import { app, printPreview, go } from '../lib/app.svelte';

  const p = $derived(printPreview.current);
  let busy = $state(false);
  // About 4 px per mm on screen: 80 mm paper ≈ 320 px, 58 mm ≈ 232 px.
  const widthPx = $derived(Math.round((p?.receipt?.paper_width_mm || app.settings?.printing?.paper_width_mm || 80) * 4));
  const target = $derived.by(() => {
    const t = app.settings?.printing?.bill_printer;
    if (!t || t.kind === 'dialog') return 'the print dialog';
    if (t.kind === 'network') return 'network printer ' + (t.name || '');
    return 'printer ' + (t.name || '');
  });

  function close() {
    printPreview.current = null;
  }
  async function print() {
    if (!p) return;
    busy = true;
    try {
      await p.doPrint();
      close();
    } finally {
      busy = false;
    }
  }
  function settings() {
    close();
    go('/settings/printing');
  }
</script>

{#if p}
  <div class="pp">
    <Dialog title={p.title} onclose={close}>
      <div class="stack" style="gap:10px;align-items:center">
        <div class="hint" style="align-self:stretch">
          {p.receipt?.paper_width_mm || app.settings?.printing?.paper_width_mm} mm paper · prints to {target}
        </div>
        <div class="paper-scroll">
          <Receipt receipt={p.receipt} width={widthPx} />
        </div>
        <button class="btn ghost small" onclick={settings}>Don't want this preview? Switch it off in Settings → Printing</button>
      </div>
      {#snippet footer()}
        <button class="btn" onclick={close}>Cancel</button>
        <button class="btn primary" disabled={busy} onclick={print}><Icon name="print" />Print</button>
      {/snippet}
    </Dialog>
  </div>
{/if}

<style>
  .pp :global(.overlay) {
    z-index: 70;
  }
  .paper-scroll {
    max-height: 62vh;
    overflow: auto;
    padding: 12px;
    background: var(--surface-hover);
    background: color-mix(in srgb, var(--text) 6%, transparent);
    border-radius: var(--r-md);
    align-self: stretch;
    display: flex;
    justify-content: center;
  }
</style>
