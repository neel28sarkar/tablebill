<script lang="ts">
  // Choose a folder on this computer (backups, saved PDFs and reports).
  import { onMount } from 'svelte';
  import Dialog from './Dialog.svelte';
  import Icon from './Icon.svelte';
  import { api } from '../lib/api';
  import { fail } from '../lib/app.svelte';

  let { title = 'Choose a folder', start = '', onpick, onclose }: { title?: string; start?: string; onpick: (path: string) => void; onclose: () => void } = $props();

  let path = $state('');
  let parent = $state<string | null>(null);
  let folders = $state<{ label: string; path: string }[]>([]);
  let places = $state<{ label: string; path: string }[]>([]);
  let busy = $state(false);
  let newName = $state('');
  let making = $state(false);

  async function open(p: string) {
    busy = true;
    try {
      const r = await api.get('/system/folders?path=' + encodeURIComponent(p));
      path = r.path;
      parent = r.parent;
      folders = r.folders;
      places = r.places;
    } catch (e) {
      fail(e);
      if (p) await open('');
    } finally {
      busy = false;
    }
  }
  async function makeFolder() {
    if (!newName.trim()) return;
    try {
      const r = await api.post('/system/folders', { path, name: newName.trim() });
      newName = '';
      making = false;
      await open(r.path);
    } catch (e) {
      fail(e);
    }
  }
  const crumbs = $derived.by(() => {
    if (!path) return [];
    const sep = path.includes('\\') ? '\\' : '/';
    const parts = path.split(sep).filter(Boolean);
    const out: { label: string; path: string }[] = [];
    let acc = sep === '/' ? '' : '';
    parts.forEach((p, i) => {
      acc = sep === '/' ? acc + '/' + p : i === 0 ? p + '\\' : acc.replace(/\\$/, '') + '\\' + p;
      out.push({ label: p, path: acc });
    });
    return out.slice(-4);
  });
  onMount(() => open(start || ''));
</script>

<Dialog {title} {onclose} wide>
  <div class="fp">
    <aside>
      {#each places as p}
        <button class="place" class:on={path === p.path} onclick={() => open(p.path)} title={p.path}><Icon name="folder" size={16} />{p.label}</button>
      {/each}
    </aside>
    <section>
      {#if path}
        <div class="crumbs">
          {#if parent}<button class="btn ghost icon" title="Up one folder" onclick={() => open(parent!)}><Icon name="back" /></button>{/if}
          {#each crumbs as c, i}<button class="crumb" onclick={() => open(c.path)}>{c.label}</button>{#if i < crumbs.length - 1}<span class="faint">›</span>{/if}{/each}
        </div>
        <div class="list">
          {#if busy}<div class="pad muted">Opening…</div>
          {:else if folders.length === 0}<div class="pad muted">No folders inside. You can choose this folder, or make a new one.</div>
          {:else}
            {#each folders as f}<button class="row-item" onclick={() => open(f.path)}><Icon name="folder" size={16} />{f.label}</button>{/each}
          {/if}
        </div>
        {#if making}
          <div class="row" style="gap:8px;margin-top:8px"><input class="field grow" bind:value={newName} placeholder="New folder name" maxlength="80" onkeydown={(e) => e.key === 'Enter' && makeFolder()} /><button class="btn" onclick={makeFolder}>Make</button></div>
        {/if}
      {:else}
        <p class="muted pad">Pick a place on the left. Tip: a OneDrive, Google Drive or iCloud folder keeps a copy safe even if this computer breaks — backups are encrypted, so this is safe.</p>
      {/if}
    </section>
  </div>
  {#snippet footer()}
    {#if path}<button class="btn" onclick={() => (making = !making)}><Icon name="plus" />New folder</button>{/if}
    <span class="spacer"></span>
    <button class="btn" onclick={onclose}>Cancel</button>
    <button class="btn primary" disabled={!path} onclick={() => onpick(path)}>Choose this folder</button>
  {/snippet}
</Dialog>

<style>
  .fp { display: grid; grid-template-columns: 200px 1fr; gap: 12px; min-height: 320px; }
  aside { display: flex; flex-direction: column; gap: 2px; border-right: 1px solid var(--border); padding-right: 8px; max-height: 420px; overflow: auto; }
  .place, .row-item { display: flex; align-items: center; gap: 8px; text-align: left; border: 0; background: none; color: var(--text); font: inherit; padding: 7px 8px; border-radius: var(--r-sm); cursor: pointer; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .place:hover, .row-item:hover { background: var(--surface-hover); }
  .place.on { background: var(--nav-active); }
  .crumbs { display: flex; align-items: center; gap: 4px; flex-wrap: wrap; margin-bottom: 8px; }
  .crumb { border: 0; background: none; color: var(--accent); font: inherit; cursor: pointer; padding: 2px 4px; border-radius: 4px; }
  .list { display: flex; flex-direction: column; max-height: 340px; overflow: auto; border: 1px solid var(--border); border-radius: var(--r-md); }
  @media (max-width: 640px) { .fp { grid-template-columns: 1fr; } aside { border-right: 0; max-height: 140px; } }
</style>
