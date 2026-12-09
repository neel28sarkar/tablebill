<script lang="ts">
  // Day closing: the whole day's sales at a glance, the cash drawer, and
  // the printed day-closing (Z) report.
  import { api } from '../lib/api';
  import { app, fail, toast, isOwner, withPreview, go } from '../lib/app.svelte';
  import { rupees, toPaise, dateTime, time } from '../lib/format';
  import { printReceipt } from '../lib/print';
  import Icon from '../components/Icon.svelte';
  import Dialog from '../components/Dialog.svelte';

  let { tick }: { tick: number } = $props();
  let day = $state('');
  let today = $state('');
  let d = $state<any>(null);
  let history = $state<any[]>([]);
  let busy = $state(false);

  const f = $derived(app.settings?.features || {});
  const r = $derived(d?.sales);
  const closed = $derived(d?.closed);
  const isToday = $derived(!day || day === today);

  async function load() {
    try {
      const res = await api.get('/day' + (day ? `?day=${day}` : ''));
      today = res.today;
      if (!day) day = res.today;
      d = res.summary;
      if (isOwner()) history = await api.get('/day/closings');
    } catch (e) {
      fail(e);
    }
  }
  $effect(() => {
    tick;
    day;
    load();
  });

  function shift(n: number) {
    const x = new Date(day + 'T12:00:00');
    x.setDate(x.getDate() + n);
    const s = x.toISOString().slice(0, 10);
    if (s <= today) day = s;
  }
  const dayLabel = $derived(
    day
      ? new Date(day + 'T12:00:00').toLocaleDateString('en-IN', { weekday: 'long', day: 'numeric', month: 'long', year: 'numeric' })
      : '',
  );

  async function call(fn: () => Promise<any>, ok?: string) {
    busy = true;
    try {
      const res = await fn();
      if (res?.sales) d = res;
      if (ok) toast(ok, 'ok');
      return res;
    } catch (e) {
      fail(e);
    } finally {
      busy = false;
    }
  }

  // ---- cash drawer ----
  let opening = $state<string | null>(null);
  let move = $state<{ kind: string; amount: string; reason: string } | null>(null);
  async function saveOpening() {
    const p = toPaise(opening || '0');
    if (p === null) return toast('Check the amount', 'error');
    if (await call(() => api.post('/day/opening', { amount: p }), 'Opening cash saved')) opening = null;
  }
  async function saveMove() {
    const p = toPaise(move!.amount || '0');
    if (!p) return toast('Enter the amount', 'error');
    if (await call(() => api.post('/day/cash', { kind: move!.kind, amount: p, reason: move!.reason }), 'Saved')) move = null;
  }

  // ---- close ----
  let closing = $state<{ counted: string; note: string } | null>(null);
  const countedPaise = $derived(closing ? toPaise(closing.counted || '') : null);
  const diff = $derived(countedPaise === null || !d ? null : countedPaise - d.expected_cash);
  async function closeDay() {
    const body: any = { day, note: closing!.note };
    if (f.cash_drawer !== false) {
      if (countedPaise === null || closing!.counted.trim() === '') return toast('Count the cash in the drawer and enter it', 'error');
      body.counted_cash = countedPaise;
    }
    const res = await call(() => api.post('/day/close', body), 'Day closed');
    if (res) {
      closing = null;
      if (isOwner()) history = await api.get('/day/closings');
      printZ();
    }
  }
  let reopening = $state<string | null>(null);
  async function reopen() {
    if (await call(() => api.post('/day/reopen', { day, reason: reopening }), 'Day reopened')) reopening = null;
  }

  function printZ() {
    return withPreview('Day closing report', () => api.get(`/day/receipt?day=${day}`), async () => {
      try {
        const p = await api.post(`/day/print?day=${day}`);
        if (p.printed) toast('Day closing report printed', 'ok');
        if (p.error) toast(p.error, 'error', 7000);
        if (p.dialog) printReceipt(p.dialog);
      } catch (e) {
        fail(e);
      }
    });
  }

  const modeName = (m: string) => ({ CASH: 'Cash', UPI: 'UPI', CARD: 'Card', ONLINE: 'Online', OTHER: 'Other' })[m] || m;
  const maxHour = $derived(Math.max(1, ...(r?.by_hour || []).map((h: any) => h.amount)));
  const hourLabel = (h: number) => `${((h + 11) % 12) + 1}${h < 12 ? 'am' : 'pm'}`;
</script>

<div class="page-pad">
  <header class="top">
    <div class="grow">
      <h1>Day closing</h1>
      <p class="muted">
        {dayLabel}{#if d}{' · '}{time(d.from)} to {time(d.to)}{/if}
        {#if closed}<span class="badge ok"><Icon name="check" size={13} />Closed {dateTime(closed.at)}{closed.by ? ' by ' + closed.by : ''}</span>
        {:else if isToday}<span class="badge warn">Open</span>{/if}
      </p>
    </div>
    <div class="row">
      <button class="btn ghost icon" title="Day before" onclick={() => shift(-1)}><Icon name="back" /></button>
      <input class="field" type="date" max={today} bind:value={day} aria-label="Day" />
      <button class="btn ghost icon flip" title="Next day" disabled={isToday} onclick={() => shift(1)}><Icon name="back" /></button>
    </div>
  </header>

  {#if d && r}
    <div class="hero card">
      <div>
        <div class="small muted">Total sales</div>
        <div class="amount num">{rupees(r.net_after_credit_notes)}</div>
        <div class="small muted">
          {r.bills} bill{r.bills === 1 ? '' : 's'}{#if r.bills}{' · average '}{rupees(Math.round(r.total / r.bills))}{/if}{#if r.guests}{` · ${r.guests} guests`}{/if}{#if r.first_bill}{` · bills ${r.first_bill} to ${r.last_bill}`}{/if}
        </div>
      </div>
      <span class="spacer"></span>
      <div class="row wrap">
        <button class="btn" disabled={busy} onclick={printZ}><Icon name="print" />Print report</button>
        {#if isOwner() && !closed}
          <button class="btn primary big" disabled={busy} onclick={() => (closing = { counted: '', note: '' })}><Icon name="closeday" />Close the day</button>
        {:else if isOwner() && closed}
          <button class="btn" disabled={busy} onclick={() => (reopening = '')}>Reopen</button>
        {/if}
      </div>
    </div>

    {#if d.open_orders > 0}
      <div class="note warnnote">
        <Icon name="info" />
        <span class="grow">{d.open_orders} order{d.open_orders === 1 ? ' is' : 's are'} still open ({rupees(d.open_amount)}). Bill {d.open_orders === 1 ? 'it' : 'them'} first, or they are not in today's sales.</span>
        <button class="btn" onclick={() => go('/')}>Go to tables</button>
      </div>
    {/if}
    {#if r.unpaid_bills > 0}
      <div class="note warnnote">
        <Icon name="info" />
        <span class="grow">{r.unpaid_bills} bill{r.unpaid_bills === 1 ? ' is' : 's are'} not marked paid ({rupees(r.unpaid_amount)}).</span>
        <button class="btn" onclick={() => go('/bills')}>Open bills</button>
      </div>
    {/if}

    <div class="cols">
      <section class="card pad">
        <h3>How it was paid</h3>
        {#each r.by_mode as m}
          <div class="row line"><span class="grow">{modeName(m.mode)} <span class="muted small">({m.bills})</span></span><b class="num">{rupees(m.amount)}</b></div>
        {:else}
          <p class="muted small">No payments yet.</p>
        {/each}
        {#if r.unpaid_bills}<div class="row line"><span class="grow warn">Not paid <span class="small">({r.unpaid_bills})</span></span><b class="num">{rupees(r.unpaid_amount)}</b></div>{/if}
        {#if r.split_payments}<p class="hint">{r.split_payments} bill{r.split_payments === 1 ? ' was' : 's were'} paid in parts.</p>{/if}

        <h3 style="margin-top:16px">Where it came from</h3>
        {#if r.dine_in_bills}<div class="row line"><span class="grow">Dine-in <span class="muted small">({r.dine_in_bills})</span></span><b class="num">{rupees(r.dine_in_total)}</b></div>{/if}
        {#if r.takeaway_bills}<div class="row line"><span class="grow">Takeaway <span class="muted small">({r.takeaway_bills})</span></span><b class="num">{rupees(r.takeaway_total)}</b></div>{/if}
        {#each r.by_source as o}
          <div class="row line"><span class="grow">{o.source} <span class="muted small">({o.bills})</span></span><b class="num">{rupees(o.amount)}</b></div>
          {#if o.commission}<div class="row line small muted"><span class="grow">&nbsp;&nbsp;less {o.source} commission (estimate)</span><span class="num">−{rupees(o.commission)}</span></div>{/if}
        {/each}
        {#if !r.bills}<p class="muted small">No bills yet.</p>{/if}

        <h3 style="margin-top:16px">Totals</h3>
        <div class="row line"><span class="grow">Items</span><span class="num">{rupees(r.subtotal)}</span></div>
        {#if r.item_discount + r.discount}<div class="row line"><span class="grow">Discounts</span><span class="num">−{rupees(r.item_discount + r.discount)}</span></div>{/if}
        {#if r.service_charge}<div class="row line"><span class="grow">Service charge</span><span class="num">{rupees(r.service_charge)}</span></div>{/if}
        {#if r.cgst + r.sgst}<div class="row line"><span class="grow">CGST + SGST</span><span class="num">{rupees(r.cgst + r.sgst)}</span></div>{/if}
        {#if r.round_off}<div class="row line"><span class="grow">Round off</span><span class="num">{rupees(r.round_off)}</span></div>{/if}
        <div class="row line"><b class="grow">Net sales</b><b class="num">{rupees(r.total)}</b></div>
        {#if r.credit_notes}<div class="row line"><span class="grow">Credit notes ({r.credit_notes})</span><span class="num">−{rupees(r.credit_note_total)}</span></div>{/if}
        {#if r.cancelled.length}<div class="row line small muted"><span class="grow">Cancelled bills (not counted)</span><span>{r.cancelled.length}</span></div>{/if}
      </section>

      {#if f.cash_drawer !== false}
        <section class="card pad">
          <div class="row"><h3 class="grow">Cash drawer</h3>
            {#if isToday && !closed}
              <button class="btn small" onclick={() => (move = { kind: 'out', amount: '', reason: '' })}>Money out</button>
              <button class="btn small" onclick={() => (move = { kind: 'in', amount: '', reason: '' })}>Money in</button>
            {/if}
          </div>
          <div class="row line">
            <span class="grow">Opening cash{#if d.opened_by}<span class="muted small">{' · ' + d.opened_by}</span>{/if}</span>
            {#if isToday && !closed}<button class="linkish" onclick={() => (opening = d.opening_cash ? (d.opening_cash / 100).toFixed(2) : '')}>{d.opening_cash ? rupees(d.opening_cash) : 'Enter'}</button>
            {:else}<span class="num">{rupees(d.opening_cash)}</span>{/if}
          </div>
          <div class="row line"><span class="grow">+ Cash sales</span><span class="num">{rupees(d.cash_sales)}</span></div>
          {#if d.cash_in}<div class="row line"><span class="grow">+ Money in</span><span class="num">{rupees(d.cash_in)}</span></div>{/if}
          {#if d.cash_out}<div class="row line"><span class="grow">− Money out</span><span class="num">{rupees(d.cash_out)}</span></div>{/if}
          {#if d.cash_refunds}<div class="row line"><span class="grow">− Cash refunds</span><span class="num">{rupees(d.cash_refunds)}</span></div>{/if}
          <div class="row line strong"><b class="grow">Should be in the drawer</b><b class="num">{rupees(d.expected_cash)}</b></div>
          {#if closed}
            <div class="row line"><span class="grow">Counted</span><span class="num">{rupees(closed.counted_cash)}</span></div>
            <div class="row line"><b class="grow">{closed.difference === 0 ? 'Matches' : closed.difference > 0 ? 'Extra' : 'Short'}</b><b class="num" style="color:{closed.difference === 0 ? 'var(--ok)' : 'var(--danger)'}">{rupees(Math.abs(closed.difference))}</b></div>
            {#if closed.note}<p class="small muted">Note: {closed.note}</p>{/if}
          {/if}
          {#if d.moves.length}
            <div class="small muted" style="margin-top:10px">Money in and out</div>
            {#each d.moves as m (m.id)}
              <div class="row line small"><span class="muted">{time(m.at)}</span><span class="grow">{m.reason}{m.by ? ' · ' + m.by : ''}</span><span class="num">{m.kind === 'in' ? '+' : '−'}{rupees(m.amount)}</span></div>
            {/each}
          {/if}
        </section>
      {/if}

      {#if r.by_hour.length}
        <section class="card pad">
          <h3>Hour by hour</h3>
          {#each r.by_hour as h}
            <div class="hour">
              <span class="small muted hl">{hourLabel(h.hour)}</span>
              <span class="barwrap"><span class="bar" style="width:{(h.amount / maxHour) * 100}%"></span></span>
              <span class="num small">{rupees(h.amount)}</span>
            </div>
          {/each}
        </section>
      {/if}

      {#if r.items.length}
        <section class="card pad">
          <h3>Items sold</h3>
          {#each r.items.slice(0, 15) as it}
            <div class="row line small"><span class="num muted" style="width:34px">{it.qty}×</span><span class="grow">{it.name}</span><span class="num">{rupees(it.amount)}</span></div>
          {/each}
          {#if r.items.length > 15}<p class="hint">and {r.items.length - 15} more — see Reports or the printed report.</p>{/if}
          {#if r.addons.length}
            <div class="small muted" style="margin-top:10px">Extras</div>
            {#each r.addons as x}
              <div class="row line small"><span class="num muted" style="width:34px">{x.qty}×</span><span class="grow">{x.name}</span><span class="num">{rupees(x.amount)}</span></div>
            {/each}
          {/if}
        </section>
      {/if}
    </div>

    {#if isOwner() && history.length}
      <h3 style="margin-top:22px">Earlier closings</h3>
      <div class="card list">
        {#each history as h (h.day)}
          <button class="item" onclick={() => (day = h.day)}>
            <span class="grow">{new Date(h.day + 'T12:00:00').toLocaleDateString('en-IN', { weekday: 'short', day: 'numeric', month: 'short' })}</span>
            <span class="muted small">{h.closed.bills} bills</span>
            <b class="num">{rupees(h.closed.total)}</b>
            {#if h.closed.difference}<span class="badge {h.closed.difference < 0 ? 'danger' : 'warn'}">{h.closed.difference < 0 ? 'Short' : 'Extra'} {rupees(Math.abs(h.closed.difference))}</span>{/if}
          </button>
        {/each}
      </div>
    {/if}
  {:else}
    <div class="center"><div class="spinner"></div></div>
  {/if}
</div>

{#if opening !== null}
  <Dialog title="Opening cash" onclose={() => (opening = null)}>
    <label class="lbl"><span>Cash in the drawer at the start of the day (₹)</span><input class="field num" inputmode="decimal" bind:value={opening} /></label>
    {#snippet footer()}
      <button class="btn" onclick={() => (opening = null)}>Cancel</button>
      <button class="btn primary" disabled={busy} onclick={saveOpening}>Save</button>
    {/snippet}
  </Dialog>
{/if}

{#if move}
  <Dialog title={move.kind === 'in' ? 'Money put in the drawer' : 'Money taken out of the drawer'} onclose={() => (move = null)}>
    <div class="stack">
      <label class="lbl"><span>Amount (₹)</span><input class="field num" inputmode="decimal" bind:value={move.amount} /></label>
      <label class="lbl"><span>What for</span><input class="field" bind:value={move.reason} maxlength="80" placeholder={move.kind === 'in' ? 'e.g. Change from the bank' : 'e.g. Milk, vegetables, gas'} /></label>
      <p class="hint">Entries can't be changed or deleted. To fix one, add another.</p>
    </div>
    {#snippet footer()}
      <button class="btn" onclick={() => (move = null)}>Cancel</button>
      <button class="btn primary" disabled={busy || !move?.amount || (move?.reason.trim().length ?? 0) < 2} onclick={saveMove}>Save</button>
    {/snippet}
  </Dialog>
{/if}

{#if closing}
  <Dialog title="Close {dayLabel}" onclose={() => (closing = null)}>
    <div class="stack">
      <div class="row"><span class="grow">Total sales</span><b class="num">{rupees(r.net_after_credit_notes)}</b></div>
      {#if f.cash_drawer !== false}
        <div class="row"><span class="grow">Cash that should be in the drawer</span><b class="num">{rupees(d.expected_cash)}</b></div>
        <label class="lbl"><span>Cash you counted (₹)</span><input class="field num big-input" inputmode="decimal" bind:value={closing.counted} placeholder="Count the notes and coins" /></label>
        {#if diff !== null && closing.counted.trim() !== ''}
          <div class="note" class:warnnote={diff !== 0}>
            {#if diff === 0}<Icon name="check" />The cash matches.{:else if diff < 0}<Icon name="info" />The drawer is <b>{rupees(-diff)} short</b>.{:else}<Icon name="info" />There is <b>{rupees(diff)} extra</b> in the drawer.{/if}
          </div>
        {/if}
      {/if}
      {#if d.open_orders > 0}<p class="small" style="color:var(--warn)">{d.open_orders} order(s) are still open and won't be in this closing.</p>{/if}
      <label class="lbl"><span>Note (optional)</span><input class="field" bind:value={closing.note} maxlength="200" placeholder="e.g. ₹50 given as change to table 4 by mistake" /></label>
      <p class="hint">The day-closing report prints after you close. You can reopen the day later if a bill comes in late.</p>
    </div>
    {#snippet footer()}
      <button class="btn" onclick={() => (closing = null)}>Cancel</button>
      <button class="btn primary" disabled={busy} onclick={closeDay}><Icon name="closeday" />Close day</button>
    {/snippet}
  </Dialog>
{/if}

{#if reopening !== null}
  <Dialog title="Reopen {dayLabel}?" onclose={() => (reopening = null)}>
    <p class="muted">The closing is undone (it stays in the activity log). Close the day again when you're ready.</p>
    <label class="lbl"><span>Reason</span><input class="field" bind:value={reopening} placeholder="e.g. A late bill came in" /></label>
    {#snippet footer()}
      <button class="btn" onclick={() => (reopening = null)}>Cancel</button>
      <button class="btn primary" disabled={busy || (reopening?.trim().length ?? 0) < 3} onclick={reopen}>Reopen</button>
    {/snippet}
  </Dialog>
{/if}

<style>
  .page-pad {
    padding: 24px 28px 40px;
    max-width: 1200px;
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
  .top .badge {
    margin-left: 6px;
  }
  .flip :global(svg) {
    transform: rotate(180deg);
  }
  .hero {
    display: flex;
    align-items: center;
    gap: 16px;
    padding: 18px 20px;
    flex-wrap: wrap;
    margin-bottom: 12px;
  }
  .hero .amount {
    font-size: 2.4em;
    font-weight: 700;
    font-family: var(--font-display);
    letter-spacing: -0.02em;
  }
  .cols {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(300px, 1fr));
    gap: 12px;
    align-items: start;
  }
  .pad {
    padding: 14px 16px;
  }
  .pad h3 {
    margin: 0 0 6px;
  }
  .line {
    padding: 5px 0;
    border-bottom: 1px solid var(--border);
    gap: 8px;
  }
  .line.strong {
    border-top: 2px solid var(--border);
  }
  .warn {
    color: var(--warn);
  }
  .note {
    padding: 10px 12px;
    border-radius: var(--r-md);
    background: var(--surface-2);
    display: flex;
    gap: 10px;
    align-items: center;
    margin-bottom: 10px;
  }
  .warnnote {
    background: var(--warn-bg);
    color: var(--warn);
  }
  .linkish {
    border: none;
    background: none;
    color: var(--accent);
    font-weight: 600;
    cursor: pointer;
    padding: 0;
  }
  .hour {
    display: grid;
    grid-template-columns: 44px 1fr 90px;
    align-items: center;
    gap: 8px;
    padding: 3px 0;
  }
  .hl {
    text-align: right;
  }
  .barwrap {
    height: 10px;
    background: var(--surface-2);
    border-radius: 6px;
    overflow: hidden;
  }
  .bar {
    display: block;
    height: 100%;
    background: var(--accent);
    border-radius: 6px;
  }
  .hour .num {
    text-align: right;
  }
  .big-input {
    font-size: 1.4em;
    padding: 10px 12px;
  }
  .list .item {
    display: flex;
    gap: 12px;
    align-items: center;
    width: 100%;
    padding: 10px 14px;
    border: none;
    border-bottom: 1px solid var(--border);
    background: none;
    cursor: pointer;
    text-align: left;
  }
  .list .item:hover {
    background: var(--surface-hover);
  }
  .center {
    display: grid;
    place-items: center;
    padding: 60px;
  }
</style>
