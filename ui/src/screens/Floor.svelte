<script lang="ts">
  import { api } from '../lib/api';
  import { app, go, fail, isOwner, loadSettings } from '../lib/app.svelte';
  import { rupees, since } from '../lib/format';
  import Icon from '../components/Icon.svelte';
  import Dialog from '../components/Dialog.svelte';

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

  const f = $derived(app.settings?.features || {});
  const takeaways = $derived(floor.filter((t) => t.takeaway && !t.source));
  const onlineOrders = $derived(floor.filter((t) => t.takeaway && t.source));
  const sections = $derived.by(() => {
    const m = new Map<string, any[]>();
    if (f.dine_in_enabled === false) return [];
    for (const t of floor.filter((x) => !x.takeaway)) {
      const k = t.table.section || '';
      if (!m.has(k)) m.set(k, []);
      m.get(k)!.push(t);
    }
    return [...m.entries()];
  });
  const busy = $derived(floor.filter((t) => t.order_id && !t.takeaway));
  const platforms = $derived((f.online_platforms || []).filter((p: any) => p.active));

  // ---------- online order (Swiggy, Zomato…) ----------
  let onl = $state<{ platform: string; ref: string } | null>(null);
  function openOnline() {
    onl = { platform: platforms[0]?.name || '', ref: '' };
  }
  async function startOnline() {
    starting = true;
    try {
      const o = await api.post('/online/orders', { platform: onl!.platform, order_ref: onl!.ref });
      onl = null;
      go('/table/' + o.table_id);
    } catch (e) {
      fail(e);
    } finally {
      starting = false;
    }
  }
  const timeOf = (at: string) => {
    const [h, m] = at.slice(11, 16).split(':').map(Number);
    return `${((h + 11) % 12) + 1}:${String(m).padStart(2, '0')} ${h < 12 ? 'am' : 'pm'}`;
  };
  let starting = $state(false);
  async function newTakeaway() {
    starting = true;
    try {
      const o = await api.post('/takeaway');
      go('/table/' + o.table_id);
    } catch (e) {
      fail(e);
    } finally {
      starting = false;
    }
  }

  // ---------- Getting started checklist (owner) ----------
  let menuCount = $state<number | null>(null);
  let userCount = $state<number | null>(null);
  $effect(() => {
    if (!isOwner() || app.settings?.onboarding?.checklist_hidden) return;
    api.get('/menu?all=1').then((m) => (menuCount = m.length)).catch(() => {});
    api.get('/users').then((u) => (userCount = u.length)).catch(() => {});
  });
  const steps = $derived.by(() => {
    const st = app.settings;
    if (!st) return [];
    return [
      { done: !!st.business?.address_line1, label: 'Add your address (and GSTIN / FSSAI number if you have them)', path: '/settings/restaurant' },
      { done: (menuCount ?? 0) > 0, label: 'Add your menu (or import it from Excel)', path: '/menu' },
      { done: !!st.onboarding?.printer_tested, label: 'Choose your printer and print a test page', path: '/settings/printing' },
      { done: !!st.upi?.vpa && !!st.onboarding?.upi_checked, label: 'Add your UPI ID and check the ₹1 test QR', path: '/settings/payments' },
      { done: (userCount ?? 0) > 1, label: 'Add your staff and their PINs', path: '/settings/people' },
    ];
  });
  const showChecklist = $derived(
    isOwner() && !app.settings?.practice && !app.settings?.onboarding?.checklist_hidden && menuCount !== null && steps.some((x) => !x.done),
  );
  async function hideChecklist() {
    try {
      await api.post('/onboarding/checklist_hidden');
      await loadSettings();
    } catch (e) {
      fail(e);
    }
  }
  const running = $derived(floor.filter((t) => t.order_id).reduce((a, t) => a + t.amount, 0));
</script>

<div class="page-pad">
  <header class="top">
    <div>
      <h1>{f.dine_in_enabled === false ? 'Orders' : 'Tables'}</h1>
      <p class="muted">
        {#if f.dine_in_enabled !== false}{busy.length} of {floor.filter((t) => !t.takeaway).length} tables occupied{/if}{#if takeaways.length}{f.dine_in_enabled !== false ? ' · ' : ''}{takeaways.length} takeaway{/if}{#if onlineOrders.length}{` · ${onlineOrders.length} online`}{/if}{#if running}{` · running ${rupees(running)}`}{/if}
      </p>
    </div>
    {#if f.takeaway_enabled !== false}
      <button class="btn primary big" data-tour="takeaway" disabled={starting} onclick={newTakeaway} title="Start an order with no table (parcel / counter)"><Icon name="plus" />New takeaway</button>
    {/if}
    {#if f.online_orders && platforms.length}
      <button class="btn big" disabled={starting} onclick={openOnline} title="An order from Swiggy, Zomato or another app"><Icon name="bag" />Online order</button>
    {/if}
    {#if f.reservations}
      <button class="btn big" onclick={() => go('/bookings')} title="Table bookings"><Icon name="calendar" />Bookings</button>
    {/if}
    <span class="spacer"></span>
    <div class="legend small muted" data-tour="legend">
      <span><i class="dot free"></i>Free</span>
      <span><i class="dot busy"></i>Occupied</span>
      {#if app.settings?.features?.kot_enabled}<span><i class="dot kot"></i>Not sent to kitchen</span>{/if}
    </div>
  </header>

  {#if showChecklist}
    <div class="card checklist" data-tour="checklist">
      <div class="row">
        <h3 class="grow">Getting started · {steps.filter((x) => x.done).length} of {steps.length} done</h3>
        <button class="btn ghost" onclick={hideChecklist} title="Hide this list">Hide</button>
      </div>
      <div class="bar"><span style="width:{(steps.filter((x) => x.done).length / steps.length) * 100}%"></span></div>
      {#each steps as st}
        <button class="step" class:done={st.done} onclick={() => go(st.path)}>
          <span class="tick">{#if st.done}<Icon name="check" size={14} />{/if}</span>
          <span class="grow">{st.label}</span>
          {#if !st.done}<Icon name="chevron" size={16} />{/if}
        </button>
      {/each}
    </div>
  {/if}

  {#if onlineOrders.length}
    <div class="section-title">Online orders</div>
    <div class="grid" style="margin-bottom:8px">
      {#each onlineOrders as t (t.order_id)}
        <button class="tile occupied takeaway" class:kot={t.pending_kot > 0 && f.kot_enabled} onclick={() => go('/table/' + t.table.id)}>
          <div class="row"><span class="tname">{t.table.name}</span><span class="spacer"></span><span class="badge busy">Online</span></div>
          <div class="amt num">{rupees(t.amount)}</div>
          <div class="row small"><span class="muted">{t.items} item{t.items === 1 ? '' : 's'}</span><span class="spacer"></span><span class="muted" data-now={now}>{since(t.opened_at)}</span></div>
        </button>
      {/each}
    </div>
  {/if}

  {#if takeaways.length}
    <div class="section-title">Takeaway</div>
    <div class="grid" style="margin-bottom:8px">
      {#each takeaways as t (t.order_id)}
        <button class="tile occupied takeaway" class:kot={t.pending_kot > 0 && f.kot_enabled} onclick={() => go('/table/' + t.table.id)}>
          <div class="row"><span class="tname">{t.table.name}</span><span class="spacer"></span><span class="badge busy">Takeaway</span></div>
          <div class="amt num">{rupees(t.amount)}</div>
          <div class="row small"><span class="muted">{t.items} item{t.items === 1 ? '' : 's'}</span><span class="spacer"></span><span class="muted" data-now={now}>{since(t.opened_at)}</span></div>
        </button>
      {/each}
    </div>
  {/if}

  {#if loaded && floor.length === 0 && f.dine_in_enabled !== false && f.takeaway_enabled === false}
    <div class="empty card">
      <div class="big">🍽️</div>
      <p>No tables yet.</p>
      {#if isOwner()}<button class="btn primary" onclick={() => go('/settings/tables')}><Icon name="plus" />Add tables</button>{/if}
    </div>
  {/if}

  {#each sections as [name, tables], si (name)}
    {#if sections.length > 1 || name}<div class="section-title">{name || 'Main area'}</div>{/if}
    <div class="grid">
      {#each tables as t, ti (t.table.id)}
        {@const occupied = !!t.order_id}
        <button data-tour={si === 0 && ti === 0 ? 'table-tile' : undefined} class="tile" class:occupied class:kot={t.pending_kot > 0 && app.settings?.features?.kot_enabled} onclick={() => go('/table/' + t.table.id)}>
          <div class="row">
            <span class="tname">{t.table.name}</span>
            <span class="spacer"></span>
            <span class="seats small"><Icon name="user" size={14} />{t.guests ?? t.table.seats}</span>
          </div>
          {#if occupied}
            <div class="amt num">{rupees(t.amount)}</div>
            <div class="row small">
              <span class="muted">{t.items} item{t.items === 1 ? '' : 's'}{t.part_billed ? ' left · part billed' : ''}</span>
              <span class="spacer"></span>
              <span class="muted" data-now={now}>{since(t.opened_at)}</span>
            </div>
          {:else if t.booking}
            <div class="booked small"><Icon name="calendar" size={13} />Booked {timeOf(t.booking.at)}</div>
            <div class="small muted">{t.booking.name} · {t.booking.guests}</div>
          {:else}
            <div class="free-label">Free</div>
          {/if}
        </button>
      {/each}
    </div>
  {/each}
</div>

{#if onl}
  <Dialog title="Online order" onclose={() => (onl = null)}>
    <div class="stack">
      <div class="lbl">
        <span>From</span>
        <div class="seg">
          {#each platforms as p}<button class:on={onl.platform === p.name} onclick={() => (onl!.platform = p.name)}>{p.name}</button>{/each}
        </div>
      </div>
      <label class="lbl">
        <span>{onl.platform} order number</span>
        <input class="field mono" bind:value={onl.ref} maxlength="30" placeholder="e.g. 4417" onkeydown={(e) => e.key === 'Enter' && onl?.ref.trim() && startOnline()} />
      </label>
      <p class="hint">Type the order number shown in the {onl.platform} partner app, then add the items. The bill and reports show it as a {onl.platform} order.</p>
    </div>
    {#snippet footer()}
      <button class="btn" onclick={() => (onl = null)}>Cancel</button>
      <button class="btn primary" disabled={starting || !onl?.ref.trim()} onclick={startOnline}>Start order</button>
    {/snippet}
  </Dialog>
{/if}

<style>
  .booked {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    color: var(--accent);
    font-weight: 600;
    margin-top: 8px;
  }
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
  .checklist {
    padding: 14px 16px 8px;
    margin-bottom: 18px;
    border-left: 4px solid var(--accent);
  }
  .checklist .bar {
    height: 6px;
    border-radius: 6px;
    background: var(--surface-2);
    margin: 8px 0 6px;
    overflow: hidden;
  }
  .checklist .bar span {
    display: block;
    height: 100%;
    background: var(--ok);
    transition: width 0.4s;
  }
  .step {
    display: flex;
    align-items: center;
    gap: 10px;
    width: 100%;
    border: none;
    background: none;
    padding: 8px 4px;
    text-align: left;
    cursor: pointer;
    border-radius: var(--r-md);
  }
  .step:hover {
    background: var(--surface-hover);
  }
  .step.done {
    color: var(--text-3);
    text-decoration: line-through;
  }
  .tick {
    width: 20px;
    height: 20px;
    border-radius: 50%;
    border: 2px solid var(--border-strong);
    display: grid;
    place-items: center;
    flex: none;
  }
  .step.done .tick {
    background: var(--ok);
    border-color: var(--ok);
    color: #fff;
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
    border-color: var(--accent);
    border-color: color-mix(in srgb, var(--accent) 55%, transparent);
    background: var(--surface);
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
  .tile.takeaway {
    border-style: dashed;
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
