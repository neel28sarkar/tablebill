<script lang="ts">
  // Help centre: the full user guide (same text as the PDF), tours, practice and printable guides.
  import { marked } from 'marked';
  import { api } from '../lib/api';
  import { app, fail } from '../lib/app.svelte';
  import Icon from '../components/Icon.svelte';

  let { onTour, onPractice }: { onTour: () => void; onPractice: () => void } = $props();

  // The manual chapters, bundled from docs/manual/*.md at build time.
  const files = import.meta.glob('../../../docs/manual/[0-9]*.md', { query: '?raw', import: 'default', eager: true }) as Record<string, string>;
  const chapters = Object.keys(files)
    .sort()
    .map((k) => {
      const md = files[k];
      const title = (md.match(/^#\s+(.+)$/m) || [, k])[1] as string;
      return { id: k.split('/').pop()!.replace('.md', ''), title, md };
    });

  let q = $state('');
  let current = $state(chapters[0]?.id || '');
  const shown = $derived(
    q.trim()
      ? chapters.filter((c) => c.md.toLowerCase().includes(q.trim().toLowerCase()))
      : chapters,
  );
  const chapter = $derived(chapters.find((c) => c.id === current) || chapters[0]);
  const html = $derived(
    chapter
      ? (marked.parse(chapter.md, { async: false }) as string).replace(/src="img\//g, 'src="/manual/img/')
      : '',
  );

  async function openPdf(name: string, file: string) {
    if (app.local) {
      try {
        await api.post('/help/open-guide', { name });
      } catch (e) {
        fail(e);
      }
    } else {
      window.open('/manual/' + file, '_blank', 'noopener');
    }
  }
</script>

<div class="layout">
  <aside class="toc">
    <h2 style="padding:0 8px 10px">Help</h2>
    <input class="field" placeholder="Search the guide" bind:value={q} />
    <div class="quick stack">
      <button class="btn" onclick={onTour}><Icon name="chevron" />Guided tour</button>
      {#if !app.settings?.practice}<button class="btn" onclick={onPractice}><Icon name="refresh" />Practice mode</button>{/if}
    </div>
    <div class="section-title">User guide</div>
    {#each shown as c (c.id)}
      <button class="tab" class:on={c.id === chapter?.id} onclick={() => (current = c.id)}>{c.title}</button>
    {:else}
      <p class="muted small" style="padding:0 8px">Nothing found for “{q}”.</p>
    {/each}
    <div class="section-title">Print or save</div>
    <button class="tab" onclick={() => openPdf('user-guide', 'TableBill-User-Guide.pdf')}><Icon name="pdf" size={16} />Full user guide (PDF)</button>
    <button class="tab" onclick={() => openPdf('cheat-sheet', 'TableBill-Counter-Cheat-Sheet.pdf')}><Icon name="pdf" size={16} />Counter cheat sheet</button>
    <button class="tab" onclick={() => openPdf('waiter-card', 'TableBill-Waiter-Card.pdf')}><Icon name="pdf" size={16} />Waiter phone card</button>
  </aside>
  <article class="doc">
    {#if chapter}{@html html}{:else}<p class="muted">The user guide is not included in this build.</p>{/if}
  </article>
</div>

<style>
  .layout {
    display: flex;
    height: 100%;
    min-height: 0;
  }
  .toc {
    width: 260px;
    flex: none;
    padding: 24px 10px;
    border-right: 1px solid var(--border);
    overflow: auto;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .quick {
    margin: 10px 0 4px;
    gap: 6px;
  }
  .tab {
    display: flex;
    gap: 8px;
    align-items: center;
    text-align: left;
    padding: 7px 10px;
    border: none;
    background: none;
    border-radius: var(--r-md);
    cursor: pointer;
  }
  .tab:hover {
    background: var(--surface-hover);
  }
  .tab.on {
    background: var(--nav-active);
    font-weight: 600;
  }
  .doc {
    flex: 1;
    overflow: auto;
    padding: 28px 40px 80px;
    max-width: 860px;
    line-height: 1.6;
  }
  .doc :global(h1) {
    margin-bottom: 12px;
  }
  .doc :global(h2) {
    margin: 26px 0 8px;
  }
  .doc :global(img) {
    max-width: 100%;
    border-radius: var(--r-lg);
    box-shadow: var(--shadow-pop);
    margin: 8px 0 4px;
  }
  .doc :global(table) {
    border-collapse: collapse;
    margin: 8px 0;
  }
  .doc :global(td),
  .doc :global(th) {
    border: 1px solid var(--border);
    padding: 6px 10px;
    text-align: left;
  }
  .doc :global(code) {
    background: var(--surface-2);
    padding: 1px 5px;
    border-radius: 4px;
  }
  .doc :global(blockquote) {
    margin: 10px 0;
    padding: 8px 14px;
    border-left: 4px solid var(--accent);
    background: var(--surface-2);
    border-radius: 0 var(--r-md) var(--r-md) 0;
  }
  @media (max-width: 760px) {
    .layout {
      flex-direction: column;
    }
    .toc {
      width: auto;
      border-right: none;
      border-bottom: 1px solid var(--border);
      max-height: 40vh;
    }
    .doc {
      padding: 16px;
    }
  }
</style>
