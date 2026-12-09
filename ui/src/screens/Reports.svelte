<script lang="ts">
  import { api } from '../lib/api';
  import { app, fail, toast } from '../lib/app.svelte';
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

  async function print() {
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
</script>

<div class="page-pad">
  <header class="top">
    <h1 class="grow">Reports</h1>
    <button class="btn" onclick={print}><Icon name="print" />Print</button>
    <button class="btn" onclick={csv}><Icon name="download" />{app.local ? 'Save Excel (CSV)' : 'Download CSV'}</button>
  </header>
  <div class="row wrap" style="gap:12px;margin-bottom:16px">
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
        </div>
        <h3 class="pad">By payment</h3>
        <div class="list">
          {#each rep.by_mode as m}
            <div class="item"><span class="grow">{m.mode} <span class="faint">({m.bills})</span></span><span class="num">{rupees(m.amount)}</span></div>
          {/each}
          {#if rep.unpaid_bills}<div class="item"><span class="grow">Not paid <span class="faint">({rep.unpaid_bills})</span></span><span class="num">{rupees(rep.unpaid_amount)}</span></div>{/if}
          {#if !rep.by_mode.length && !rep.unpaid_bills}<div class="item muted">No payments</div>{/if}
        </div>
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
    background: color-mix(in srgb, var(--accent) 10%, transparent);
    border-radius: 0 4px 4px 0;
    pointer-events: none;
  }
  .amt {
    width: 100px;
    text-align: right;
  }
</style>
