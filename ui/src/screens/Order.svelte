<script lang="ts">
  import { onMount } from 'svelte';
  import { api } from '../lib/api';
  import { app, go, toast, fail, isOwner, canDiscount, withPreview } from '../lib/app.svelte';
  import { rupees, fromPaise, toPaise, toBp, bpLabel, discountText } from '../lib/format';
  import { printReceipt } from '../lib/print';
  import Icon from '../components/Icon.svelte';
  import Dialog from '../components/Dialog.svelte';
  import Switch from '../components/Switch.svelte';
  import BillActions from '../components/BillActions.svelte';

  let { tableId, tick }: { tableId: number; tick: number } = $props();

  let tables = $state<any[]>([]);
  let categories = $state<any[]>([]);
  let menu = $state<any[]>([]);
  let order = $state<any>(null);
  let cat = $state<number | 'all'>('all');
  let q = $state('');
  let pane = $state<'menu' | 'order'>('menu');
  let busy = $state(false);

  // dialogs
  let portionFor = $state<any>(null);
  let lineEdit = $state<any>(null);
  let showBill = $state(false);
  let doneBill = $state<any>(null);
  let custom = $state<{ name: string; price: string; qty: number } | null>(null);
  let moving = $state(false);
  let merging = $state<any[] | null>(null);
  let voiding = $state<string | null>(null);
  // Item with portions and/or extras to choose.
  let chooser = $state<{ item: any; portion: string; addons: string[] } | null>(null);
  // A bill made from part of the order: stay on the table afterwards.
  let stayAfterBill = $state(false);

  const found = $derived(tables.find((t) => t.id === tableId));
  const takeaway = $derived(order?.kind === 'takeaway' || (!found && tables.length > 0));
  const table = $derived(found || { id: tableId, name: order?.table_name || 'Takeaway', seats: 0 });
  const f = $derived(app.settings?.features || {});
  const pendingKot = $derived(order ? order.lines.filter((l: any) => l.qty !== l.kot_qty).length : 0);
  const lines = $derived(order ? order.lines.filter((l: any) => l.qty > 0) : []);
  const openLines = $derived(lines.filter((l: any) => l.qty > (l.billed_qty || 0)));
  const itemCount = $derived(openLines.reduce((a: number, l: any) => a + l.qty - (l.billed_qty || 0), 0));
  const online = $derived(!!order?.source);

  onMount(async () => {
    try {
      [tables, categories, menu] = await Promise.all([api.get('/tables'), api.get('/categories'), api.get('/menu')]);
    } catch (e) {
      fail(e);
    }
  });
  async function loadOrder() {
    try {
      order = await api.get(`/tables/${tableId}/order`);
    } catch (e) {
      fail(e);
    }
  }
  $effect(() => {
    tick;
    loadOrder();
  });
  // Refresh the menu when the owner edits it elsewhere.
  onMount(() => {
    const h = async (e: any) => {
      if (e.detail?.event === 'menu.updated') {
        [categories, menu] = await Promise.all([api.get('/categories'), api.get('/menu')]);
      }
    };
    window.addEventListener('tablebill', h);
    return () => window.removeEventListener('tablebill', h);
  });

  const shown = $derived.by(() => {
    const s = q.trim().toLowerCase();
    return menu.filter(
      (m) =>
        (cat === 'all' || m.category_id === cat) &&
        (!s || m.name.toLowerCase().includes(s) || (m.code && m.code.toLowerCase().startsWith(s))),
    );
  });

  async function call(fn: () => Promise<any>) {
    busy = true;
    try {
      const r = await fn();
      if (r && r.lines) order = r;
      return r;
    } catch (e) {
      fail(e);
    } finally {
      busy = false;
    }
  }

  /** Extras offered with an item: its own, then its category's. */
  function extrasFor(item: any): any[] {
    const out = [...(item.addons || [])];
    const c = categories.find((c) => c.id === item.category_id);
    for (const a of c?.addons || []) {
      if (!out.some((o) => o.name.toLowerCase() === a.name.toLowerCase())) out.push(a);
    }
    return out;
  }
  function pick(item: any) {
    if (extrasFor(item).length) {
      chooser = { item, portion: item.portions.length > 1 ? '' : item.portions[0]?.name || '', addons: [] };
    } else if (item.portions.length > 1) portionFor = item;
    else add(item, item.portions[0]?.name || '');
  }
  const chooserPrice = $derived.by(() => {
    if (!chooser) return 0;
    const p = chooser.item.portions.find((p: any) => p.name === chooser!.portion) || chooser.item.portions[0];
    const extras = extrasFor(chooser.item).filter((a) => chooser!.addons.includes(a.name));
    return (p?.price || 0) + extras.reduce((a, x) => a + x.price, 0);
  });
  async function add(item: any, portion: string, addons: string[] = []) {
    portionFor = null;
    chooser = null;
    const r = await call(() => api.post(`/tables/${tableId}/items`, { item_id: item.id, portion, qty: 1, addons }));
    if (r) flash = item.id;
    setTimeout(() => (flash = null), 400);
  }
  let flash = $state<number | null>(null);

  const setQty = (line: any, qty: number) => call(() => api.post(`/lines/${line.id}`, { qty }));

  function openLine(l: any) {
    const d = l.discount || { type: 'none' };
    lineEdit = {
      line: l,
      qty: l.qty,
      note: l.note,
      dtype: d.type,
      dval: d.type === 'percent' ? bpLabel(d.value) : d.type === 'amount' ? fromPaise(d.value) : '',
    };
  }
  function lineDiscount(e: any) {
    if (e.dtype === 'percent') {
      const bp = toBp(e.dval || '0');
      return bp === null ? null : { type: 'percent', value: bp };
    }
    if (e.dtype === 'amount') {
      const p = toPaise(e.dval || '0');
      return p === null ? null : { type: 'amount', value: p };
    }
    return { type: 'none' };
  }
  async function saveLine() {
    const e = lineEdit;
    const discount = canDiscount() ? lineDiscount(e) : undefined;
    if (discount === null) return toast('Check the discount', 'error');
    const r = await call(() => api.post(`/lines/${e.line.id}`, { qty: e.qty, note: e.note, discount }));
    if (r) lineEdit = null;
  }

  async function sendKot() {
    const r = await call(() => api.post(`/orders/${order.id}/kot`));
    if (!r) return;
    if (r.nothing_new) return toast('Nothing new for the kitchen');
    if (r.kitchen_screen) toast('Sent to the kitchen screen', 'ok');
    if (r.printed) toast(f.kitchen_screen ? 'Sent to the kitchen screen and printed' : 'Sent to kitchen', 'ok');
    if (r.error) toast(r.error, 'error', 7000);
    if (r.dialog) printReceipt(r.dialog);
    loadOrder();
  }

  async function guests() {
    const g = prompt('How many guests?', String(order?.guests ?? table?.seats ?? ''));
    if (g === null) return;
    const n = parseInt(g, 10);
    await call(() => api.post(`/tables/${tableId}/guests`, { guests: isNaN(n) ? null : n }));
  }

  async function addCustom() {
    const c = custom!;
    const price = toPaise(c.price);
    if (price === null) return toast('Enter a price', 'error');
    const r = await call(() => api.post(`/tables/${tableId}/custom`, { name: c.name, price, qty: c.qty }));
    if (r) custom = null;
  }

  async function moveTo(id: number) {
    const r = await call(() => api.post(`/orders/${order.id}/move`, { table_id: id }));
    if (r) {
      moving = false;
      go('/table/' + id);
    }
  }
  async function openMerge() {
    try {
      const fl = await api.get('/floor');
      merging = fl.filter((x: any) => x.order_id && x.order_id !== order.id && !x.source && !x.part_billed);
    } catch (e) {
      fail(e);
    }
  }
  async function mergeFrom(x: any) {
    const r = await call(() => api.post(`/orders/${order.id}/merge`, { from_order: x.order_id }));
    if (r) {
      merging = null;
      toast(`${x.table.name} merged into ${table?.name}`, 'ok');
    }
  }
  async function openEarlierBill(id: number) {
    try {
      stayAfterBill = true;
      doneBill = await api.get(`/bills/${id}`);
    } catch (e) {
      fail(e);
    }
  }
  async function doVoid() {
    const r = await call(() => api.post(`/orders/${order.id}/void`, { reason: voiding }));
    if (r !== undefined) {
      voiding = null;
      toast('Table cleared', 'ok');
      go('/');
    }
  }

  // ---------- bill dialog ----------
  let bd = $state({ type: 'none', val: '', sc: false, name: '', phone: '' });
  let preview = $state<any>(null);
  // Split bill: how many of each item go on this bill (null = everything left).
  let pickQty = $state<Record<number, number> | null>(null);
  function openBill() {
    bd = { type: 'none', val: '', sc: !!f.service_charge_default_on && !takeaway, name: '', phone: '' };
    pickQty = null;
    showBill = true;
  }
  function startSplit() {
    pickQty = Object.fromEntries(openLines.map((l: any) => [l.id, 0]));
  }
  const pickedCount = $derived(pickQty ? Object.values(pickQty).reduce((a, b) => a + b, 0) : 0);
  const pickedAll = $derived(
    !pickQty || openLines.every((l: any) => (pickQty![l.id] || 0) === l.qty - (l.billed_qty || 0)),
  );
  const billOpts = $derived.by(() => {
    let discount: any = { type: 'none' };
    if (bd.type === 'percent') discount = { type: 'percent', value: toBp(bd.val || '0') ?? 0 };
    if (bd.type === 'amount') discount = { type: 'amount', value: toPaise(bd.val || '0') ?? 0 };
    const items = pickQty
      ? Object.entries(pickQty)
          .filter(([, q]) => q > 0)
          .map(([id, q]) => ({ line_id: Number(id), qty: q }))
      : null;
    return {
      discount,
      service_charge: f.service_charge_enabled ? bd.sc : null,
      customer_name: bd.name || null,
      customer_phone: bd.phone || null,
      items,
    };
  });
  $effect(() => {
    if (!showBill || !order) return;
    const o = billOpts;
    if (o.items && !o.items.length) {
      preview = null;
      return;
    }
    const t = setTimeout(() => {
      api.post(`/orders/${order.id}/preview`, o).then((p) => (preview = p)).catch(() => {});
    }, 150);
    return () => clearTimeout(t);
  });
  async function makeBill() {
    const partial = !pickedAll;
    const r = await call(() => api.post(`/orders/${order.id}/bill`, { ...billOpts, print: true }));
    if (!r) return;
    showBill = false;
    stayAfterBill = partial;
    if (partial) await loadOrder();
    else order = null;
    doneBill = r.bill;
    const p = r.print;
    if (p?.printed) toast('Bill printed', 'ok');
    if (p?.error) toast(p.error, 'error', 7000);
    if (p?.dialog) printReceipt(p.dialog);
  }
</script>

<div class="order-screen" class:show-order={pane === 'order'}>
  <!-- ============ MENU ============ -->
  <section class="menu-pane">
    <header class="bar">
      <button class="btn ghost icon" title="Back to tables" onclick={() => go('/')}><Icon name="back" /></button>
      <h2 class="grow">{table?.name ?? 'Table'}</h2>
      <div class="search" data-tour="menu-search">
        <Icon name="search" size={16} />
        <input class="field" placeholder="Search menu or code" bind:value={q} title="Type part of a name or a short code" />
      </div>
    </header>
    <div class="chips" data-tour="menu-cats">
      <button class="chip" class:on={cat === 'all'} onclick={() => (cat = 'all')}>All</button>
      {#each categories as c (c.id)}
        <button class="chip" class:on={cat === c.id} onclick={() => (cat = c.id)}>{c.name}</button>
      {/each}
      <button class="chip add" onclick={() => (custom = { name: '', price: '', qty: 1 })}><Icon name="plus" size={14} />Other item</button>
    </div>
    <div class="items" data-tour="menu-items">
      {#each shown as m (m.id)}
        <button class="item-tile" class:flash={flash === m.id} disabled={busy} onclick={() => pick(m)}>
          <div class="row" style="align-items:flex-start">
            {#if m.veg !== null}<span class="veg" class:non={m.veg === false}></span>{/if}
            <span class="iname">{m.name}</span>
          </div>
          <div class="row small">
            <span class="price num">
              {#if m.portions.length > 1}{rupees(Math.min(...m.portions.map((p: any) => p.price)))}+{:else}{rupees(m.portions[0]?.price)}{/if}
            </span>
            <span class="spacer"></span>
            {#if m.code}<span class="faint mono">{m.code}</span>{/if}
          </div>
        </button>
      {:else}
        <div class="empty grow">
          {#if menu.length === 0}
            <p>The menu is empty.</p>
            {#if isOwner()}<button class="btn primary" onclick={() => go('/menu')}>Add menu items</button>{/if}
          {:else}
            <p>No items match “{q}”.</p>
          {/if}
        </div>
      {/each}
    </div>
  </section>

  <!-- ============ ORDER ============ -->
  <section class="ticket">
    <header class="bar ticket-head">
      <button class="btn ghost icon only-phone" onclick={() => (pane = 'menu')}><Icon name="back" /></button>
      <div class="grow">
        <h2>{table?.name ?? ''}</h2>
        {#if online}
          <span class="badge busy">Online order · {order.source}</span>
        {:else if takeaway}
          <span class="badge busy">Takeaway · no table</span>
        {:else}
        <button class="linkish small muted" onclick={guests} disabled={!order} title="Set the number of guests">
          <Icon name="user" size={13} />{order?.guests ? `${order.guests} guests` : `${table?.seats ?? ''} chairs`}
        </button>
        {/if}
      </div>
      {#if order}
        <span class="row" style="gap:2px" data-tour="order-tools">
        {#if !online}
        <button class="btn ghost icon" title={takeaway ? 'Guests decided to sit: move to a table' : 'Move to another table'} onclick={() => (moving = true)}><Icon name="move" /></button>
        {/if}
        {#if f.merge_tables !== false && !online}
        <button class="btn ghost icon" title="Merge another table's order into this one" onclick={openMerge}><Icon name="merge" /></button>
        {/if}
        <button class="btn ghost icon" title="Clear table without a bill" onclick={() => (voiding = '')}><Icon name="trash" /></button>
        </span>
      {/if}
    </header>

    {#if order?.bills?.length}
      <div class="earlier">
        <span class="small muted">Already billed:</span>
        {#each order.bills as b (b.id)}
          <button class="chip small" onclick={() => openEarlierBill(b.id)} title="Open this bill">
            {b.number} · {rupees(b.total)} · {b.status === 'paid' ? 'Paid' : b.status === 'cancelled' ? 'Cancelled' : 'Not paid'}
          </button>
        {/each}
      </div>
    {/if}
    <div class="lines" data-tour="order-lines">
      {#if !lines.length}
        <div class="empty"><div class="big">🧾</div><p>Tap items on the menu to add them.</p></div>
      {/if}
      {#each lines as l (l.id)}
        <div class="line" class:new={f.kot_enabled && l.qty !== l.kot_qty} class:done={l.billed_qty && l.billed_qty >= l.qty}>
          <button class="lmain" title="Change quantity, add a kitchen note or a discount" onclick={() => openLine(l)}>
            <span class="lname">{l.item_name}{#if l.portion}<span class="muted">{' · ' + l.portion}</span>{/if}</span>
            {#if l.addons?.length}<span class="small extras">+ {l.addons.map((a: any) => a.name).join(', ')}</span>{/if}
            {#if l.billed_qty}<span class="small billed">{l.billed_qty === l.qty ? 'All billed' : `${l.billed_qty} billed, ${l.qty - l.billed_qty} left`}</span>{/if}
            {#if l.note}<span class="small muted"><Icon name="note" size={12} /> {l.note}</span>{/if}
            {#if l.discount?.type && l.discount.type !== 'none'}<span class="small disc">{discountText(l.discount)}</span>{/if}
            {#if f.kot_enabled}
              <span class="small {l.qty === l.kot_qty ? 'faint' : 'kotnew'}">{l.qty === l.kot_qty ? 'In kitchen' : l.kot_qty ? `+${l.qty - l.kot_qty} new` : 'New'}</span>
            {/if}
          </button>
          <div class="qty">
            <button class="step" disabled={busy || l.qty <= (l.billed_qty || 0)} onclick={() => setQty(l, l.qty - 1)} aria-label="Less" title="One less"><Icon name="minus" size={15} /></button>
            <span class="num">{l.qty}</span>
            <button class="step" disabled={busy} onclick={() => setQty(l, l.qty + 1)} aria-label="More" title="One more"><Icon name="plus" size={15} /></button>
          </div>
          <div class="lamt num">
            {#if l.discount?.type && l.discount.type !== 'none'}<s class="faint small">{rupees(l.unit_price * (l.qty - (l.billed_qty || 0)))}</s>{/if}
            {rupees(lineNet(l))}
          </div>
        </div>
      {/each}
    </div>

    <footer class="ticket-foot">
      <div class="row"><span class="muted">{itemCount} item{itemCount === 1 ? '' : 's'}</span><span class="spacer"></span><span class="sum num">{rupees(order?.subtotal || 0)}</span></div>
      {#if f.gst_enabled || f.service_charge_enabled}<div class="hint right">{f.service_charge_enabled ? 'Service charge' : ''}{f.service_charge_enabled && f.gst_enabled ? ' and ' : ''}{f.gst_enabled ? 'GST' : ''} added on the bill</div>{/if}
      <div class="actions">
        {#if f.kot_enabled}
          <button class="btn big" data-tour="btn-kitchen" title="Send new items to the kitchen printer" disabled={busy || !pendingKot} onclick={sendKot}><Icon name="kitchen" />Kitchen{pendingKot ? ` (${pendingKot})` : ''}</button>
        {/if}
        <button class="btn primary big grow" data-tour="btn-bill" title="Make the bill and free the table" disabled={busy || !openLines.length} onclick={openBill}><Icon name="print" />Print Bill</button>
      </div>
    </footer>
  </section>

  {#if pane === 'menu'}
    <button class="fab only-phone" onclick={() => (pane = 'order')}>
      <Icon name="bills" />Order · {itemCount} · {rupees(order?.subtotal || 0)}
    </button>
  {/if}
</div>

<script module lang="ts">
  // Net amount of a line after its discount (mirrors the server maths).
  export function lineNet(l: any, k?: number): number {
    const billed = l.billed_qty || 0;
    const open = k ?? Math.max(0, l.qty - billed);
    const gross = l.unit_price * open;
    const d = l.discount;
    if (!d || d.type === 'none') return gross;
    if (d.type === 'percent') {
      const disc = Math.min(gross, Math.round((gross * d.value) / 10000));
      return gross - disc;
    }
    // A ₹ discount is shared across all units of the line.
    if (!l.qty) return gross;
    const share = Math.floor((d.value * (billed + open)) / l.qty) - Math.floor((d.value * billed) / l.qty);
    return gross - Math.min(gross, share);
  }
</script>

{#if portionFor}
  <Dialog title={portionFor.name} onclose={() => (portionFor = null)}>
    <div class="portions">
      {#each portionFor.portions as p}
        <button class="btn big portion" onclick={() => add(portionFor, p.name)}>
          <span>{p.name || 'Regular'}</span><span class="num">{rupees(p.price)}</span>
        </button>
      {/each}
    </div>
  </Dialog>
{/if}

{#if chooser}
  <Dialog title={chooser.item.name} onclose={() => (chooser = null)}>
    <div class="stack">
      {#if chooser.item.portions.length > 1}
        <div class="lbl">
          <span>Portion</span>
          <div class="portions">
            {#each chooser.item.portions as p}
              <button class="btn portion" class:primary={chooser.portion === p.name} onclick={() => (chooser!.portion = p.name)}>
                <span>{p.name || 'Regular'}</span><span class="num">{rupees(p.price)}</span>
              </button>
            {/each}
          </div>
        </div>
      {/if}
      <div class="lbl">
        <span>Extras</span>
        <div class="extras-list">
          {#each extrasFor(chooser.item) as x (x.name)}
            <label class="extra">
              <input
                type="checkbox"
                checked={chooser.addons.includes(x.name)}
                onchange={(e) => {
                  const on = (e.currentTarget as HTMLInputElement).checked;
                  chooser!.addons = on ? [...chooser!.addons, x.name] : chooser!.addons.filter((n) => n !== x.name);
                }}
              />
              <span class="grow">{x.name}</span>
              <span class="num muted">+{rupees(x.price)}</span>
            </label>
          {/each}
        </div>
      </div>
    </div>
    {#snippet footer()}
      <button class="btn" onclick={() => (chooser = null)}>Cancel</button>
      <button class="btn primary" disabled={busy || (chooser!.item.portions.length > 1 && !chooser!.portion)} onclick={() => add(chooser!.item, chooser!.portion, chooser!.addons)}>
        Add · {rupees(chooserPrice)}
      </button>
    {/snippet}
  </Dialog>
{/if}

{#if merging}
  <Dialog title="Merge into {table?.name}" onclose={() => (merging = null)}>
    {#if merging.length}
      <p class="muted">Choose the table to bring here. Its items (and what the kitchen already has) move to {table?.name}, and that table is freed.</p>
      <div class="portions">
        {#each merging as x (x.order_id)}
          <button class="btn portion" disabled={busy} onclick={() => mergeFrom(x)}>
            <span>{x.table.name}</span><span class="num muted">{rupees(x.amount)}</span>
          </button>
        {/each}
      </div>
    {:else}
      <p class="muted">No other table has an order right now.</p>
    {/if}
  </Dialog>
{/if}

{#if lineEdit}
  <Dialog title={lineEdit.line.item_name + (lineEdit.line.portion ? ' · ' + lineEdit.line.portion : '')} onclose={() => (lineEdit = null)}>
    <div class="stack">
      <div class="row">
        <span class="grow">Quantity</span>
        <div class="qty big">
          <button class="step" onclick={() => (lineEdit.qty = Math.max(0, lineEdit.qty - 1))}><Icon name="minus" /></button>
          <span class="num">{lineEdit.qty}</span>
          <button class="step" onclick={() => lineEdit.qty++}><Icon name="plus" /></button>
        </div>
      </div>
      <label class="lbl"><span>Note for the kitchen</span><input class="field" bind:value={lineEdit.note} placeholder="e.g. less spicy, no onion" maxlength="120" /></label>
      {#if canDiscount()}
        <div class="lbl">
          <span>Discount on this item</span>
          <div class="row wrap">
            <div class="seg">
              <button class:on={lineEdit.dtype === 'none'} onclick={() => (lineEdit.dtype = 'none')}>None</button>
              <button class:on={lineEdit.dtype === 'percent'} onclick={() => (lineEdit.dtype = 'percent')}>%</button>
              <button class:on={lineEdit.dtype === 'amount'} onclick={() => (lineEdit.dtype = 'amount')}>₹</button>
            </div>
            {#if lineEdit.dtype !== 'none'}
              <input class="field num" style="width:120px" inputmode="decimal" bind:value={lineEdit.dval} placeholder={lineEdit.dtype === 'percent' ? '10' : '50'} />
              {@const prev = lineNet({ ...lineEdit.line, qty: lineEdit.qty, discount: lineDiscount(lineEdit) || { type: 'none' } })}
              <span class="muted small">= {rupees(lineEdit.line.unit_price * lineEdit.qty - prev)} off · {rupees(prev)}</span>
            {/if}
          </div>
        </div>
      {/if}
      {#if lineEdit.line.kot_qty > 0 && lineEdit.qty < lineEdit.line.kot_qty}
        <p class="small" style="color:var(--warn)">The kitchen already has {lineEdit.line.kot_qty}. Reducing will show a cancellation on the next kitchen ticket.</p>
      {/if}
    </div>
    {#snippet footer()}
      <button class="btn" onclick={() => (lineEdit = null)}>Cancel</button>
      <button class="btn primary" disabled={busy} onclick={saveLine}>Save</button>
    {/snippet}
  </Dialog>
{/if}

{#if custom}
  <Dialog title="Item not on the menu" onclose={() => (custom = null)}>
    <div class="stack">
      <label class="lbl"><span>Name</span><input class="field" bind:value={custom.name} placeholder="e.g. Chef's special" /></label>
      <div class="grid2">
        <label class="lbl"><span>Price (₹)</span><input class="field num" inputmode="decimal" bind:value={custom.price} /></label>
        <label class="lbl"><span>Quantity</span><input class="field num" type="number" min="1" bind:value={custom.qty} /></label>
      </div>
    </div>
    {#snippet footer()}
      <button class="btn" onclick={() => (custom = null)}>Cancel</button>
      <button class="btn primary" disabled={!custom?.name || busy} onclick={addCustom}>Add</button>
    {/snippet}
  </Dialog>
{/if}

{#if moving}
  <Dialog title="Move to which table?" onclose={() => (moving = false)}>
    <div class="portions">
      {#each tables.filter((t) => t.id !== tableId) as t (t.id)}
        <button class="btn" onclick={() => moveTo(t.id)}>{t.name}</button>
      {/each}
    </div>
    <p class="hint">Only free tables can be chosen.</p>
  </Dialog>
{/if}

{#if voiding !== null}
  <Dialog title="Clear {table?.name} without a bill?" onclose={() => (voiding = null)}>
    <p>Use this when an order was entered by mistake or the guests left. It is recorded in the activity log.</p>
    {#if lines.length}<label class="lbl"><span>Reason</span><input class="field" bind:value={voiding} placeholder="e.g. entered by mistake" /></label>{/if}
    {#snippet footer()}
      <button class="btn" onclick={() => (voiding = null)}>Keep order</button>
      <button class="btn danger solid" disabled={busy || (lines.length > 0 && !voiding?.trim())} onclick={doVoid}>Clear table</button>
    {/snippet}
  </Dialog>
{/if}

{#if showBill && order}
  <Dialog title="Bill for {table?.name}" onclose={() => (showBill = false)}>
    <div class="stack">
      {#if f.split_bills !== false && (openLines.length > 1 || openLines.some((l: any) => l.qty - (l.billed_qty || 0) > 1))}
        <div class="seg">
          <button class:on={!pickQty} onclick={() => (pickQty = null)}>Everything</button>
          <button class:on={!!pickQty} onclick={startSplit} title="Bill only some items now (separate bills)"><Icon name="split" size={15} />Split bill</button>
        </div>
      {/if}
      {#if pickQty}
        <div class="picklist">
          <p class="small muted">Choose what goes on this bill. The rest stays on the table for the next bill.</p>
          {#each openLines as l (l.id)}
            {@const left = l.qty - (l.billed_qty || 0)}
            <div class="row pick">
              <span class="grow">{l.item_name}{l.portion ? ' · ' + l.portion : ''}{#if l.addons?.length}<span class="small muted">{' + ' + l.addons.map((a: any) => a.name).join(', ')}</span>{/if}</span>
              <span class="small muted">of {left}</span>
              <div class="qty">
                <button class="step" disabled={!pickQty[l.id]} onclick={() => pickQty![l.id]--} aria-label="Less"><Icon name="minus" size={15} /></button>
                <span class="num">{pickQty[l.id] || 0}</span>
                <button class="step" disabled={(pickQty[l.id] || 0) >= left} onclick={() => (pickQty![l.id] = (pickQty![l.id] || 0) + 1)} aria-label="More"><Icon name="plus" size={15} /></button>
              </div>
              <button class="btn ghost small" onclick={() => (pickQty![l.id] = left)}>All</button>
            </div>
          {/each}
        </div>
      {/if}
      {#if canDiscount()}
        <div class="lbl">
          <span>Discount on the whole bill</span>
          <div class="row wrap">
            <div class="seg">
              <button class:on={bd.type === 'none'} onclick={() => (bd.type = 'none')}>None</button>
              <button class:on={bd.type === 'percent'} onclick={() => (bd.type = 'percent')}>%</button>
              <button class:on={bd.type === 'amount'} onclick={() => (bd.type = 'amount')}>₹</button>
            </div>
            {#if bd.type !== 'none'}
              <input class="field num" style="width:120px" inputmode="decimal" bind:value={bd.val} placeholder={bd.type === 'percent' ? '10' : '100'} />
            {/if}
          </div>
        </div>
      {/if}
      {#if f.service_charge_enabled}
        <Switch bind:checked={bd.sc} label={`Service charge ${bpLabel(f.service_charge_bp)}%`} hint="Remove it if the guest asks" />
      {/if}
      <div class="grid2">
        <label class="lbl"><span>Customer name (optional)</span><input class="field" bind:value={bd.name} maxlength="60" /></label>
        <label class="lbl"><span>Mobile (optional)</span><input class="field num" inputmode="tel" bind:value={bd.phone} maxlength="15" /></label>
      </div>
      {#if preview}
        <div class="card summary">
          <div class="row"><span>Items total</span><span class="spacer"></span><span class="num">{rupees(preview.subtotal)}</span></div>
          {#if preview.item_discount}<div class="row"><span>Item discounts</span><span class="spacer"></span><span class="num">−{rupees(preview.item_discount)}</span></div>{/if}
          {#if preview.discount}<div class="row"><span>Bill discount</span><span class="spacer"></span><span class="num">−{rupees(preview.discount)}</span></div>{/if}
          {#if preview.service_charge}<div class="row"><span>Service charge</span><span class="spacer"></span><span class="num">{rupees(preview.service_charge)}</span></div>{/if}
          {#if preview.cgst}<div class="row"><span>CGST + SGST</span><span class="spacer"></span><span class="num">{rupees(preview.cgst + preview.sgst)}</span></div>{/if}
          {#if preview.round_off}<div class="row"><span>Round off</span><span class="spacer"></span><span class="num">{rupees(preview.round_off)}</span></div>{/if}
          <div class="row total"><span>Total</span><span class="spacer"></span><span class="num">{rupees(preview.total)}</span></div>
        </div>
      {/if}
      {#if pickQty && !pickedAll && pickedCount}
        <p class="hint">This bill takes {pickedCount} item{pickedCount === 1 ? '' : 's'}. The rest stays on {table?.name}.</p>
      {/if}
      <p class="hint">After printing, the bill is final. Mistakes are fixed by revising or cancelling it (owner).</p>
    </div>
    {#snippet footer()}
      <button class="btn" onclick={() => (showBill = false)}>Back</button>
      <button class="btn primary" disabled={busy || (!!pickQty && !pickedCount)} onclick={() => withPreview('Bill preview', () => api.post(`/orders/${order.id}/bill-preview`, billOpts), makeBill)}><Icon name="print" />{pickQty && !pickedAll ? 'Print this bill' : 'Print Bill'}</button>
    {/snippet}
  </Dialog>
{/if}

{#if doneBill}
  <Dialog title="Bill {doneBill.number}" onclose={() => (stayAfterBill ? ((doneBill = null), loadOrder()) : go('/'))}>
    <BillActions bind:bill={doneBill} onchange={loadOrder} />
    {#snippet footer()}
      {#if stayAfterBill && order?.status === 'open'}
        <button class="btn primary" onclick={() => ((doneBill = null), loadOrder())}>Back to {table?.name}</button>
      {:else}
        <button class="btn primary" onclick={() => go('/')}>Done</button>
      {/if}
    {/snippet}
  </Dialog>
{/if}

<style>
  .order-screen {
    display: grid;
    grid-template-columns: 1fr 380px;
    height: 100%;
    min-height: 0;
  }
  .menu-pane {
    display: flex;
    flex-direction: column;
    min-height: 0;
    min-width: 0;
  }
  .bar {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 14px 18px 10px;
  }
  .search {
    position: relative;
    width: min(280px, 45%);
  }
  .search :global(svg) {
    position: absolute;
    left: 10px;
    top: 50%;
    transform: translateY(-50%);
    color: var(--text-3);
  }
  .search input {
    padding-left: 32px;
  }
  .chips {
    display: flex;
    gap: 6px;
    padding: 0 18px 10px;
    overflow-x: auto;
    flex: none;
  }
  .chip {
    flex: none;
    border: 1px solid var(--border);
    background: var(--surface);
    border-radius: 999px;
    padding: 6px 14px;
    cursor: pointer;
    display: inline-flex;
    align-items: center;
    gap: 4px;
    transition: background 0.1s;
  }
  .chip:hover {
    background: var(--surface-hover);
  }
  .chip.on {
    background: var(--accent);
    color: var(--accent-text);
    border-color: transparent;
  }
  .chip.add {
    border-style: dashed;
    color: var(--text-2);
  }
  .items {
    flex: 1;
    overflow: auto;
    padding: 4px 18px 90px;
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(150px, 1fr));
    gap: 10px;
    align-content: start;
  }
  .item-tile {
    display: flex;
    flex-direction: column;
    justify-content: space-between;
    gap: 8px;
    min-height: 84px;
    padding: 10px 12px;
    text-align: left;
    border-radius: var(--r-lg);
    border: 1px solid var(--border);
    background: var(--surface);
    box-shadow: var(--shadow-card);
    cursor: pointer;
    transition: transform 0.08s, background 0.15s;
  }
  .item-tile:hover {
    background: var(--surface);
    background: color-mix(in srgb, var(--accent) 5%, var(--surface));
  }
  .item-tile:active {
    transform: scale(0.97);
  }
  .item-tile.flash {
    background: var(--surface);
    background: color-mix(in srgb, var(--ok) 18%, var(--surface));
  }
  .iname {
    font-weight: 500;
    line-height: 1.25;
  }
  .veg {
    margin-top: 3px;
  }
  .price {
    font-weight: 600;
  }

  .ticket {
    display: flex;
    flex-direction: column;
    min-height: 0;
    background: var(--surface);
    border-left: 1px solid var(--border);
  }
  .ticket-head {
    border-bottom: 1px solid var(--border);
  }
  .linkish {
    border: none;
    background: none;
    padding: 0;
    cursor: pointer;
    display: inline-flex;
    gap: 4px;
    align-items: center;
  }
  .lines {
    flex: 1;
    overflow: auto;
  }
  .line {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 8px 12px 8px 16px;
    border-bottom: 1px solid var(--border);
    animation: slide-in 0.15s ease-out;
  }
  .line.new {
    box-shadow: inset 3px 0 0 var(--warn);
  }
  .lmain {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 2px;
    border: none;
    background: none;
    text-align: left;
    cursor: pointer;
    padding: 2px 0;
  }
  .lname {
    font-weight: 500;
  }
  .disc {
    color: var(--ok);
    font-weight: 600;
  }
  .extras {
    color: var(--text-2);
  }
  .billed {
    color: var(--accent);
    font-weight: 600;
  }
  .line.done {
    opacity: 0.55;
  }
  .earlier {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    align-items: center;
    padding: 8px 14px;
    border-bottom: 1px solid var(--border);
    background: var(--surface-2);
  }
  .extras-list {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .extra {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 8px 10px;
    border-radius: var(--r-md);
    cursor: pointer;
  }
  .extra:hover {
    background: var(--surface-hover);
  }
  .extra input {
    width: 18px;
    height: 18px;
  }
  .picklist {
    display: flex;
    flex-direction: column;
    gap: 6px;
    max-height: 40vh;
    overflow: auto;
  }
  .pick {
    gap: 8px;
    padding: 4px 0;
    border-bottom: 1px solid var(--border);
  }
  .kotnew {
    color: var(--warn);
    font-weight: 600;
  }
  .qty {
    display: flex;
    align-items: center;
    gap: 2px;
    background: var(--surface-2);
    border-radius: 999px;
    padding: 2px;
  }
  .qty .num {
    min-width: 22px;
    text-align: center;
    font-weight: 600;
  }
  .qty.big .num {
    min-width: 40px;
    font-size: 1.2em;
  }
  .step {
    width: 28px;
    height: 28px;
    border-radius: 50%;
    border: none;
    background: var(--surface);
    display: grid;
    place-items: center;
    cursor: pointer;
    box-shadow: var(--shadow-card);
  }
  .qty.big .step {
    width: 38px;
    height: 38px;
  }
  .step:active {
    transform: scale(0.92);
  }
  .lamt {
    width: 84px;
    text-align: right;
    display: flex;
    flex-direction: column;
    align-items: flex-end;
  }
  .ticket-foot {
    border-top: 1px solid var(--border);
    padding: 12px 16px max(14px, env(safe-area-inset-bottom));
    display: flex;
    flex-direction: column;
    gap: 6px;
    background: var(--surface-2);
  }
  .sum {
    font-size: 1.35em;
    font-weight: 700;
  }
  .actions {
    display: flex;
    gap: 8px;
    margin-top: 4px;
  }
  .portions {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(140px, 1fr));
    gap: 8px;
  }
  .portion {
    justify-content: space-between;
  }
  .summary {
    padding: 12px 14px;
    display: flex;
    flex-direction: column;
    gap: 4px;
    background: var(--surface-2);
  }
  .summary .total {
    border-top: 1px solid var(--border);
    margin-top: 4px;
    padding-top: 6px;
    font-size: 1.2em;
    font-weight: 700;
  }
  .fab {
    display: none;
  }
  .only-phone {
    display: none;
  }
  @media (max-width: 760px) {
    .order-screen {
      grid-template-columns: 1fr;
      position: relative;
    }
    .ticket {
      display: none;
      border-left: none;
    }
    .show-order .ticket {
      display: flex;
    }
    .show-order .menu-pane {
      display: none;
    }
    .only-phone {
      display: inline-flex;
    }
    .search {
      width: 50%;
    }
    .items {
      grid-template-columns: repeat(auto-fill, minmax(130px, 1fr));
      padding: 4px 12px 90px;
    }
    .fab {
      display: inline-flex;
      position: fixed;
      left: 50%;
      transform: translateX(-50%);
      bottom: calc(70px + env(safe-area-inset-bottom));
      gap: 8px;
      align-items: center;
      padding: 12px 22px;
      border-radius: 999px;
      border: none;
      background: var(--accent);
      color: var(--accent-text);
      font-weight: 600;
      box-shadow: var(--shadow-pop);
      z-index: 5;
      white-space: nowrap;
    }
  }
</style>
