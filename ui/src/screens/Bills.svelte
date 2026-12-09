<script lang="ts">
  import { api } from '../lib/api';
  import { fail, go } from '../lib/app.svelte';
  import { rupees, time, dateTime, dayRange, ymd } from '../lib/format';
  import Icon from '../components/Icon.svelte';
  import Dialog from '../components/Dialog.svelte';
  import Receipt from '../components/Receipt.svelte';
  import BillActions from '../components/BillActions.svelte';

  let { tick, openId }: { tick: number; openId?: number } = $props();

  let day = $state(ymd(new Date()));
  let status = $state('');
  let q = $state('');
  let bills = $state<any[]>([]);
  let open = $state<any>(null);
  let receipt = $state<any>(null);

  async function load() {
    try {
      if (q.trim()) {
        bills = await api.get('/bills?q=' + encodeURIComponent(q.trim()));
      } else {
        const d = new Date(day + 'T00:00:00');
        const r = dayRange(d, d);
        bills = await api.get(`/bills?from=${encodeURIComponent(r.from)}&to=${encodeURIComponent(r.to)}${status ? '&status=' + status : ''}`);
      }
    } catch (e) {
      fail(e);
    }
  }
  $effect(() => {
    tick;
    day;
    status;
    const t = setTimeout(load, q ? 250 : 0);
    return () => clearTimeout(t);
  });
  $effect(() => {
    if (openId) show({ id: openId });
  });

  let versions = $state<any[]>([]);
  async function show(b: any) {
    try {
      open = await api.get('/bills/' + b.id);
      receipt = await api.get(`/bills/${b.id}/receipt`);
      versions = (await api.get(`/bills/${b.id}/versions`)).versions;
    } catch (e) {
      fail(e);
    }
  }
  async function refreshOpen() {
    if (open) {
      receipt = await api.get(`/bills/${open.id}/receipt`);
      versions = (await api.get(`/bills/${open.id}/versions`)).versions;
    }
    load();
  }
  function shift(n: number) {
    const d = new Date(day + 'T00:00:00');
    d.setDate(d.getDate() + n);
    day = ymd(d);
  }
  const totals = $derived(
    bills.filter((b) => b.status !== 'cancelled').reduce((a, b) => ({ n: a.n + 1, t: a.t + b.total }), { n: 0, t: 0 }),
  );
</script>

<div class="page-pad">
  <header class="top">
    <h1 class="grow">Bills</h1>
    <div class="search" data-tour="bill-search">
      <Icon name="search" size={16} />
      <input class="field" placeholder="Bill no., mobile or table" bind:value={q} oninput={() => load()} />
    </div>
  </header>

  {#if !q}
    <div class="row wrap filters" data-tour="bill-filters">
      <div class="row">
        <button class="btn icon" onclick={() => shift(-1)} aria-label="Previous day"><Icon name="back" /></button>
        <input class="field" type="date" bind:value={day} style="width:auto" />
        <button class="btn icon" onclick={() => shift(1)} aria-label="Next day"><span style="transform:scaleX(-1);display:flex"><Icon name="back" /></span></button>
      </div>
      <div class="seg">
        {#each [['', 'All'], ['unpaid', 'Not paid'], ['paid', 'Paid'], ['cancelled', 'Cancelled']] as [v, l]}
          <button class:on={status === v} onclick={() => (status = v)}>{l}</button>
        {/each}
      </div>
      <span class="spacer"></span>
      <span class="muted">{totals.n} {totals.n === 1 ? 'bill' : 'bills'} · <b class="num">{rupees(totals.t)}</b></span>
    </div>
  {/if}

  <div class="card">
    {#if bills.length}
      <table class="tbl">
        <thead><tr><th>Bill</th><th>Time</th><th>Table</th><th class="hide-sm">Customer</th><th class="r">Total</th><th class="r">Status</th></tr></thead>
        <tbody>
          {#each bills as b (b.id)}
            <tr class="click" onclick={() => show(b)}>
              <td class="mono">{b.number}{#if b.revision}<span class="badge warn" title="Revised after printing">Rev {b.revision}</span>{/if}</td>
              <td class="muted">{q ? dateTime(b.created_at) : time(b.created_at)}</td>
              <td>{b.table_name}</td>
              <td class="hide-sm muted">{b.customer_name || b.customer_phone || ''}</td>
              <td class="r num"><b>{rupees(b.total)}</b></td>
              <td class="r">
                {#if b.status === 'paid'}<span class="badge ok">{b.payment_mode?.toUpperCase()}</span>
                {:else if b.status === 'cancelled'}<span class="badge danger">Cancelled</span>
                {:else}<span class="badge warn">Not paid</span>{/if}
              </td>
            </tr>
          {/each}
        </tbody>
      </table>
    {:else}
      <div class="empty"><div class="big">🧾</div><p>No bills {q ? 'found' : 'on this day'}.</p></div>
    {/if}
  </div>
</div>

{#if open}
  <Dialog title="Bill {open.number}" wide onclose={() => { open = null; if (openId) go('/bills'); }}>
    {#if versions.length > 1}
      <div class="row wrap" style="margin-bottom:12px">
        <span class="muted small">Copies:</span>
        <div class="seg">
          {#each versions as v}
            <button class:on={v.id === open.id} onclick={() => show(v)} title={v.superseded_by ? 'Old copy, kept for records' : 'Current copy'}>
              {v.revision ? `Rev ${v.revision}` : 'Original'}{v.superseded_by ? '' : ' (current)'}
            </button>
          {/each}
        </div>
      </div>
    {/if}
    <div class="detail">
      <div class="paper-col">{#if receipt}<Receipt {receipt} width={300} />{/if}</div>
      <div class="grow"><BillActions bind:bill={open} onchange={refreshOpen} onopen={(id) => show({ id })} /></div>
    </div>
    {#snippet footer()}
      <button class="btn" onclick={() => (open = null)}>Close</button>
    {/snippet}
  </Dialog>
{/if}

<style>
  .page-pad {
    padding: 24px 28px 40px;
  }
  @media (max-width: 760px) {
    .page-pad {
      padding: 16px 12px;
    }
    .hide-sm {
      display: none;
    }
  }
  .top {
    display: flex;
    align-items: center;
    gap: 12px;
    margin-bottom: 14px;
  }
  .search {
    position: relative;
    width: min(300px, 55%);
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
  .filters {
    margin-bottom: 12px;
    gap: 12px;
  }
  .detail {
    display: flex;
    gap: 24px;
    align-items: flex-start;
  }
  .paper-col {
    background: var(--surface-2);
    padding: 16px;
    border-radius: var(--r-lg);
    flex: none;
    max-height: 70vh;
    overflow: auto;
  }
  @media (max-width: 760px) {
    .detail {
      flex-direction: column-reverse;
    }
    .paper-col {
      align-self: center;
    }
  }
</style>
