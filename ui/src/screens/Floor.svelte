<script lang="ts">
  import { api } from '../lib/api';
  import { app, go, fail, isOwner } from '../lib/app.svelte';
  import { rupees, since } from '../lib/format';
  import Icon from '../components/Icon.svelte';

  let { tick }: { tick: number } = $props();
  let floor = $state<any[]>([]);
  let loaded = $state(false);
  let now = $state(Date.now());

  async function load() {
    try {
      floor = await api.get('/floor');
      loaded = true;
    } catch (e) {
      fail(e);
    }
  }
  $effect(() => {
    tick;
    load();
  });
  $effect(() => {
    const t = setInterval(() => (now = Date.now()), 30000);
    return () => clearInterval(t);
  });

  const sections = $derived.by(() => {
    const m = new Map<string, any[]>();
    for (const t of floor) {
      const k = t.table.section || '';
      if (!m.has(k)) m.set(k, []);
      m.get(k)!.push(t);
    }
    return [...m.entries()];
  });
  const busy = $derived(floor.filter((t) => t.order_id));
  const running = $derived(busy.reduce((a, t) => a + t.amount, 0));
</script>

<div class="page-pad">
  <header class="top">
    <div>
      <h1>Tables</h1>
      <p class="muted">
        {busy.length} of {floor.length} occupied{#if busy.length} · running {rupees(running)}{/if}
      </p>
    </div>
    <span class="spacer"></span>
    <div class="legend small muted">
      <span><i class="dot free"></i>Free</span>
      <span><i class="dot busy"></i>Occupied</span>
      {#if app.settings?.features?.kot_enabled}<span><i class="dot kot"></i>Not sent to kitchen</span>{/if}
    </div>
  </header>

  {#if loaded && floor.length === 0}
    <div class="empty card">
      <div class="big">🍽️</div>
      <p>No tables yet.</p>
      {#if isOwner()}<button class="btn primary" onclick={() => go('/settings/tables')}><Icon name="plus" />Add tables</button>{/if}
    </div>
  {/if}

  {#each sections as [name, tables] (name)}
    {#if sections.length > 1 || name}<div class="section-title">{name || 'Main area'}</div>{/if}
    <div class="grid">
      {#each tables as t (t.table.id)}
        {@const occupied = !!t.order_id}
        <button class="tile" class:occupied class:kot={t.pending_kot > 0 && app.settings?.features?.kot_enabled} onclick={() => go('/table/' + t.table.id)}>
          <div class="row">
            <span class="tname">{t.table.name}</span>
            <span class="spacer"></span>
            <span class="seats small"><Icon name="user" size={14} />{t.guests ?? t.table.seats}</span>
          </div>
          {#if occupied}
            <div class="amt num">{rupees(t.amount)}</div>
            <div class="row small">
              <span class="muted">{t.items} item{t.items === 1 ? '' : 's'}</span>
              <span class="spacer"></span>
              <span class="muted" data-now={now}>{since(t.opened_at)}</span>
            </div>
          {:else}
            <div class="free-label">Free</div>
          {/if}
        </button>
      {/each}
    </div>
  {/each}
</div>

<style>
  .page-pad {
    padding: 24px 28px 40px;
  }
  @media (max-width: 760px) {
    .page-pad {
      padding: 16px 14px 24px;
    }
  }
  .top {
    display: flex;
    align-items: flex-end;
    gap: 12px;
    margin-bottom: 14px;
    flex-wrap: wrap;
  }
  .legend {
    display: flex;
    gap: 14px;
  }
  .legend span {
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }
  .dot {
    width: 10px;
    height: 10px;
    border-radius: 50%;
    display: inline-block;
  }
  .dot.free {
    border: 1.5px solid var(--text-3);
  }
  .dot.busy {
    background: var(--accent);
  }
  .dot.kot {
    background: var(--warn);
  }
  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(150px, 1fr));
    gap: 12px;
  }
  @media (max-width: 760px) {
    .grid {
      grid-template-columns: repeat(auto-fill, minmax(120px, 1fr));
      gap: 10px;
    }
  }
  .tile {
    text-align: left;
    display: flex;
    flex-direction: column;
    gap: 6px;
    min-height: 112px;
    padding: 12px 14px;
    border-radius: var(--r-lg);
    border: 1px solid var(--border);
    background: var(--surface);
    box-shadow: var(--shadow-card);
    cursor: pointer;
    transition: transform 0.1s, box-shadow 0.15s, border-color 0.15s;
    position: relative;
    overflow: hidden;
  }
  .tile:hover {
    transform: translateY(-1px);
    box-shadow: var(--shadow-pop);
  }
  .tile:active {
    transform: scale(0.98);
  }
  .tile.occupied {
    border-color: color-mix(in srgb, var(--accent) 55%, transparent);
    background: color-mix(in srgb, var(--accent) 7%, var(--surface));
  }
  .tile.occupied::before {
    content: '';
    position: absolute;
    left: 0;
    top: 0;
    bottom: 0;
    width: 4px;
    background: var(--accent);
  }
  .tile.kot::before {
    background: var(--warn);
  }
  .tname {
    font-weight: 700;
    font-size: 1.15em;
  }
  .seats {
    display: inline-flex;
    align-items: center;
    gap: 3px;
    color: var(--text-2);
  }
  .amt {
    font-size: 1.25em;
    font-weight: 600;
    margin-top: auto;
  }
  .free-label {
    margin-top: auto;
    color: var(--text-3);
  }
</style>
