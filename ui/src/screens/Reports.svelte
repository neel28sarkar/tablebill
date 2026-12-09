<script lang="ts">
  import { api, currentToken } from '../lib/api';
  import { app, fail, toast, isOwner, go, withPreview } from '../lib/app.svelte';
  import { rupees, dayRange, ymd } from '../lib/format';
  import { printReceipt } from '../lib/print';
  import Icon from '../components/Icon.svelte';

  let { tick }: { tick: number } = $props();
  let preset = $state('today');
  let from = $state(ymd(new Date()));
  let to = $state(ymd(new Date()));
  let rep = $state<any>(null);

  function applyPreset(p: string) {
    preset = p;
    const now = new Date();
    const d = (y: number, m: number, dd: number) => ymd(new Date(y, m, dd));
    if (p === 'today') from = to = ymd(now);
    if (p === 'yesterday') from = to = d(now.getFullYear(), now.getMonth(), now.getDate() - 1);
    if (p === 'week') (from = d(now.getFullYear(), now.getMonth(), now.getDate() - ((now.getDay() + 6) % 7))), (to = ymd(now));
    if (p === 'month') (from = d(now.getFullYear(), now.getMonth(), 1)), (to = ymd(now));
  }
  const range = $derived(dayRange(new Date(from + 'T00:00:00'), new Date(to + 'T00:00:00')));
  const qs = $derived(`from=${encodeURIComponent(range.from)}&to=${encodeURIComponent(range.to)}`);

  $effect(() => {
    tick;
    api.get('/reports/sales?' + qs).then((r) => (rep = r)).catch(fail);
  });

  function print() {
    return withPreview('Sales report', () => api.get('/reports/sales/receipt?' + qs), printNow);
  }
  async function printNow() {
    try {
      const r = await api.post('/reports/sales/print?' + qs);
      if (r.printed) toast('Report printed', 'ok');
      if (r.error) toast(r.error, 'error');
      if (r.dialog) printReceipt(r.dialog);
    } catch (e) {
      fail(e);
    }
  }
  async function csv() {
    try {
      if (app.local) {
        const r = await api.post('/reports/sales/save?' + qs);
        toast('Saved to Documents › TableBill › Reports', 'ok', 5000);
        void r;
      } else {
        const blob = await api.blob('/reports/sales/csv?' + qs);
        const a = document.createElement('a');
        a.href = URL.createObjectURL(blob);
        a.download = `${ymd(new Date())}_Sales_${from}_to_${to}.csv`;
        a.click();
      }
    } catch (e) {
      fail(e);
    }
  }
  const maxItem = $derived(rep?.items?.[0]?.amount || 1);
  const maxHour = $derived(Math.max(1, ...(rep?.by_hour || []).map((h: any) => h.amount)));

  // ---------- accounting (Tally) ----------
  let acc = $state<any>(null);
  let accBusy = $state('');
  let tallyResult = $state<any>(null);
  const canExport = $derived(isOwner() && !app.settings?.practice);
  async function loadAcc() {
    if (!canExport) return;
    try {
      acc = await api.get('/accounting/preview?' + qs);
    } catch (e) {
      acc = { error: (e as any).message };
    }
  }
  $effect(() => {
    tick;
    qs;
    loadAcc();
  });
  async function accAct(name: string, fn: () => Promise<void>) {
    accBusy = name;
    try {
      await fn();
    } catch (e) {
      fail(e);
    } finally {
      accBusy = '';
      loadAcc();
    }
  }
  const checkTally = () =>
    accAct('check', async () => {
      const r = await api.post('/accounting/tally/check');
      if (r.missing.length) toast(`Connected. Create these ledgers in Tally first: ${r.missing.join(', ')}`, 'error', 9000);
      else toast(`Connected to Tally (${r.ledgers_in_tally} ledgers). All ledgers found.`, 'ok', 5000);
    });
  const sendTally = () =>
    accAct('send', async () => {
      const r = await api.post('/accounting/tally/send', { from: range.from, to: range.to });
      tallyResult = r;
      if (!r.sent) toast('Nothing new to send', 'info');
      else if (r.result?.errors) toast(`Tally reported ${r.result.errors} error(s). Nothing was marked as sent.`, 'error', 8000);
      else toast(`Sent ${r.sent} vouchers to Tally`, 'ok');
    });
  const saveXml = () =>
    accAct('file', async () => {
      if (app.local) {
        const r = await api.post('/accounting/tally/save', { from: range.from, to: range.to });
        toast(`Saved ${r.vouchers} vouchers in Documents › TableBill › Accounting`, 'ok', 6000);
      } else {
        const res = await fetch('/api/accounting/tally/xml?' + qs, { headers: { Authorization: 'Bearer ' + currentToken() } });
        if (!res.ok) throw new Error('Could not make the file');
        const blob = await res.blob();
        const a = document.createElement('a');
        a.href = URL.createObjectURL(blob);
        a.download = `${ymd(new Date())}_Tally-Vouchers_${from}_to_${to}.xml`;
        a.click();
        if (confirm('Mark these bills as sent to accounting, so they are not sent twice?')) {
          const ids = (h: string | null) => (h ? h.split(',').filter(Boolean).map(Number) : []);
          await api.post('/accounting/mark', { bill_ids: ids(res.headers.get('x-bill-ids')), credit_note_ids: ids(res.headers.get('x-credit-note-ids')), target: 'Tally XML file' });
        }
      }
    });
</script>

<div class="page-pad">
  <header class="top">
    <h1 class="grow">Reports</h1>
    <span class="row" data-tour="report-actions">
    <button class="btn" onclick={print} title="Print the report on the receipt printer"><Icon name="print" />Print</button>
    <button class="btn" onclick={csv}><Icon name="download" />{app.local ? 'Save Excel (CSV)' : 'Download CSV'}</button>
    </span>
  </header>
  <div class="row wrap" style="gap:12px;margin-bottom:16px" data-tour="report-range">
    <div class="seg">
      {#each [['today', 'Today'], ['yesterday', 'Yesterday'], ['week', 'This week'], ['month', 'This month']] as [v, l]}
        <button class:on={preset === v} onclick={() => applyPreset(v)}>{l}</button>
      {/each}
    </div>
    <div class="row">
      <input class="field" type="date" bind:value={from} oninput={() => (preset = '')} style="width:auto" />
      <span class="muted">to</span>
      <input class="field" type="date" bind:value={to} oninput={() => (preset = '')} style="width:auto" />
    </div>
  </div>

  {#if rep}
    <div class="kpis">
      <div class="card kpi"><span class="muted small">Net sales</span><b class="num">{rupees(rep.total)}</b></div>
      <div class="card kpi"><span class="muted small">Bills</span><b class="num">{rep.bills}</b></div>
      <div class="card kpi"><span class="muted small">Average bill</span><b class="num">{rupees(rep.bills ? Math.round(rep.total / rep.bills) : 0)}</b></div>
      <div class="card kpi"><span class="muted small">Not paid yet</span><b class="num" class:warn={rep.unpaid_bills}>{rupees(rep.unpaid_amount)}</b></div>
    </div>

    {#if canExport}
      <div class="card tally" data-tour="tally-card">
        <div class="row wrap">
          <div class="grow">
            <h3>Send to accounting (Tally)</h3>
            {#if acc?.error}
              <p class="small" style="color:var(--danger)">{acc.error}</p>
            {:else if acc}
              <p class="muted small">
                {#if acc.vouchers}{acc.bills} bills and {acc.credit_notes} credit notes in this period are not sent yet → {acc.vouchers} {app.settings?.tally?.voucher_mode === 'daily' ? 'daily summary' : ''} vouchers.
                {:else}Everything in this period has been sent.{/if}
                {#if acc.skipped?.length} {acc.skipped.length} unpaid bill(s) wait until paid.{/if}
              </p>
            {/if}
          </div>
          <button class="btn ghost" onclick={() => go('/settings/accounting')} title="Tally address and ledger names"><Icon name="settings" />Ledgers</button>
          <button class="btn" disabled={!!accBusy} onclick={checkTally} title="Check TableBill can reach Tally and the ledgers exist">Check Tally</button>
          <button class="btn" disabled={!!accBusy || !acc?.vouchers} onclick={saveXml} title="Make an XML file to import in Tally (Import → Transactions)"><Icon name="download" />{app.local ? 'Save XML file' : 'Download XML'}</button>
          <button class="btn primary" disabled={!!accBusy || !acc?.vouchers} onclick={sendTally} title="Send straight into Tally (Tally must be open)">{accBusy === 'send' ? 'Sending…' : 'Send to Tally'}</button>
        </div>
        {#if tallyResult?.result?.messages?.length}
          <div class="small errs">{#each tallyResult.result.messages as m}<div>• {m}</div>{/each}</div>
        {/if}
      </div>
    {/if}

    <div class="cols">
      <div class="card">
        <h3 class="pad">Summary</h3>
        <div class="list">
          <div class="item"><span class="grow">Items total</span><span class="num">{rupees(rep.subtotal)}</span></div>
          {#if rep.item_discount}<div class="item"><span class="grow">Item discounts</span><span class="num">−{rupees(rep.item_discount)}</span></div>{/if}
          {#if rep.discount}<div class="item"><span class="grow">Bill discounts</span><span class="num">−{rupees(rep.discount)}</span></div>{/if}
          {#if rep.service_charge}<div class="item"><span class="grow">Service charge</span><span class="num">{rupees(rep.service_charge)}</span></div>{/if}
          {#if rep.cgst + rep.sgst}
            <div class="item"><span class="grow">Taxable value</span><span class="num">{rupees(rep.taxable)}</span></div>
            <div class="item"><span class="grow">CGST</span><span class="num">{rupees(rep.cgst)}</span></div>
            <div class="item"><span class="grow">SGST</span><span class="num">{rupees(rep.sgst)}</span></div>
          {/if}
          {#if rep.round_off}<div class="item"><span class="grow">Round off</span><span class="num">{rupees(rep.round_off)}</span></div>{/if}
          <div class="item"><b class="grow">Net sales</b><b class="num">{rupees(rep.total)}</b></div>
          {#if rep.takeaway_bills || rep.by_source?.length}
            {#if rep.dine_in_bills}<div class="item"><span class="grow">of which dine-in <span class="faint">({rep.dine_in_bills})</span></span><span class="num">{rupees(rep.dine_in_total)}</span></div>{/if}
            {#if rep.takeaway_bills}<div class="item"><span class="grow">of which takeaway <span class="faint">({rep.takeaway_bills})</span></span><span class="num">{rupees(rep.takeaway_total)}</span></div>{/if}
            {#each rep.by_source || [] as o}
              <div class="item"><span class="grow">of which {o.source} <span class="faint">({o.bills})</span>{#if o.commission}<br /><span class="small muted">commission about {rupees(o.commission)}, you keep about {rupees(o.amount - o.commission)}</span>{/if}</span><span class="num">{rupees(o.amount)}</span></div>
            {/each}
          {/if}
          {#if rep.credit_notes}
            <div class="item"><span class="grow">Credit notes <span class="faint">({rep.credit_notes})</span></span><span class="num">−{rupees(rep.credit_note_total)}</span></div>
            <div class="item"><b class="grow">Net after credit notes</b><b class="num">{rupees(rep.net_after_credit_notes)}</b></div>
          {/if}
          {#if rep.revised_bills}
            <div class="item"><span class="grow">Bills revised after printing</span><span class="badge warn">{rep.revised_bills}</span></div>
          {/if}
        </div>
        <h3 class="pad">By payment</h3>
        <div class="list">
          {#each rep.by_mode as m}
            <div class="item"><span class="grow">{m.mode} <span class="faint">({m.bills})</span></span><span class="num">{rupees(m.amount)}</span></div>
          {/each}
          {#if rep.unpaid_bills}<div class="item"><span class="grow">Not paid <span class="faint">({rep.unpaid_bills})</span></span><span class="num">{rupees(rep.unpaid_amount)}</span></div>{/if}
          {#if !rep.by_mode.length && !rep.unpaid_bills}<div class="item muted">No payments</div>{/if}
          {#if rep.split_payments}<div class="item small muted">{rep.split_payments} bill{rep.split_payments === 1 ? '' : 's'} paid in parts (each part counted under its mode)</div>{/if}
        </div>
        {#if rep.by_hour?.length > 1}
          <h3 class="pad">By hour</h3>
          <div class="list">
            {#each rep.by_hour as h}
              <div class="item bar-item">
                <div class="bar" style="width:{Math.max(2, (h.amount / maxHour) * 100)}%"></div>
                <span class="grow">{((h.hour + 11) % 12) + 1}{h.hour < 12 ? ' am' : ' pm'}</span><span class="muted num">{h.bills} bills</span><span class="num amt">{rupees(h.amount)}</span>
              </div>
            {/each}
          </div>
        {/if}
        {#if rep.cancelled.length}
          <h3 class="pad">Cancelled bills</h3>
          <div class="list">
            {#each rep.cancelled as c}
              <div class="item"><span class="grow"><span class="mono">{c.number}</span><br /><span class="small muted">{c.reason}</span></span><span class="num">{rupees(c.total)}</span></div>
            {/each}
          </div>
        {/if}
      </div>

      <div class="card">
        <h3 class="pad">Items sold</h3>
        <div class="list">
          {#each rep.items as i}
            <div class="item bar-item">
              <div class="bar" style="width:{Math.max(2, (i.amount / maxItem) * 100)}%"></div>
              <span class="grow">{i.name}</span><span class="muted num">× {i.qty}</span><span class="num amt">{rupees(i.amount)}</span>
            </div>
          {:else}
            <div class="item muted">Nothing sold in this period</div>
          {/each}
        </div>
        {#if rep.addons?.length}
          <h3 class="pad">Extras sold</h3>
          <div class="list">
            {#each rep.addons as x}
              <div class="item"><span class="grow">{x.name}</span><span class="muted num">× {x.qty}</span><span class="num amt">{rupees(x.amount)}</span></div>
            {/each}
          </div>
        {/if}
      </div>
    </div>
  {/if}
</div>

<style>
  .page-pad {
    padding: 24px 28px 40px;
  }
  @media (max-width: 760px) {
    .page-pad {
      padding: 16px 12px;
    }
  }
  .top {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-bottom: 14px;
    flex-wrap: wrap;
  }
  .kpis {
    display: grid;
    grid-template-columns: repeat(4, 1fr);
    gap: 12px;
    margin-bottom: 16px;
  }
  @media (max-width: 760px) {
    .kpis {
      grid-template-columns: 1fr 1fr;
    }
  }
  .kpi {
    padding: 14px 16px;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .kpi b {
    font-size: 1.5em;
    font-family: var(--font-display);
  }
  .kpi b.warn {
    color: var(--warn);
  }
  .cols {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 16px;
    align-items: start;
  }
  @media (max-width: 900px) {
    .cols {
      grid-template-columns: 1fr;
    }
  }
  .tally {
    padding: 14px 16px;
    margin-bottom: 16px;
  }
  .tally p {
    margin: 4px 0 0;
  }
  .errs {
    margin-top: 8px;
    color: var(--danger);
  }
  h3.pad {
    padding: 14px 14px 4px;
  }
  .bar-item {
    position: relative;
  }
  .bar {
    position: absolute;
    left: 0;
    top: 6px;
    bottom: 6px;
    background: var(--surface-hover);
    background: color-mix(in srgb, var(--accent) 10%, transparent);
    border-radius: 0 4px 4px 0;
    pointer-events: none;
  }
  .amt {
    width: 100px;
    text-align: right;
  }
</style>
