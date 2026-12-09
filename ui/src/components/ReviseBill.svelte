<script lang="ts">
  // Correct a printed bill. The old copy is kept; a new copy "(Rev n)" is made.
  import { onMount } from 'svelte';
  import { api } from '../lib/api';
  import { app, fail, toast, canDiscount } from '../lib/app.svelte';
  import { rupees, toBp, toPaise, bpLabel, fromPaise } from '../lib/format';
  import Icon from './Icon.svelte';
  import Dialog from './Dialog.svelte';
  import Switch from './Switch.svelte';

  let { bill, onclose, ondone }: { bill: any; onclose: () => void; ondone: (r: any) => void } = $props();

  interface Line {
    from_line?: number;
    item_id?: number;
    name: string;
    portion: string;
    unit_price: number;
    qty: number;
    dtype: string;
    dval: string;
  }
  // svelte-ignore state_referenced_locally
  let lines = $state<Line[]>(
    bill.lines.map((l: any, i: number) => ({
      from_line: i,
      name: l.name,
      portion: l.portion,
      unit_price: l.unit_price,
      qty: l.qty,
      dtype: l.discount ? (l.discount_bp ? 'percent' : 'amount') : 'none',
      dval: l.discount ? (l.discount_bp ? bpLabel(l.discount_bp) : fromPaise(l.discount)) : '',
    })),
  );
  let billDisc = $state({ type: 'none', val: '' });
  // svelte-ignore state_referenced_locally
  let sc = $state(bill.service_charge > 0);
  let reason = $state('');
  let preview = $state<any>(null);
  let busy = $state(false);
  let menu = $state<any[]>([]);
  let adding = $state('');

  onMount(async () => {
    menu = await api.get('/menu').catch(() => []);
  });

  function disc(type: string, val: string) {
    if (type === 'percent') return { type, value: toBp(val || '0') ?? 0 };
    if (type === 'amount') return { type, value: toPaise(val || '0') ?? 0 };
    return { type: 'none' };
  }
  const input = $derived({
    lines: lines.map((l) => ({ from_line: l.from_line ?? null, item_id: l.item_id ?? null, portion: l.portion, qty: l.qty, discount: disc(l.dtype, l.dval) })),
    discount: disc(billDisc.type, billDisc.val),
    service_charge: sc,
    reason,
  });
  $effect(() => {
    const body = input;
    const t = setTimeout(() => {
      api.post(`/bills/${bill.id}/revise-preview`, body).then((p) => (preview = p)).catch(() => (preview = null));
    }, 200);
    return () => clearTimeout(t);
  });

  function addItem() {
    const m = menu.find((x) => String(x.id) === adding.split('|')[0]);
    if (!m) return;
    const portion = adding.split('|')[1] ?? '';
    const p = m.portions.find((x: any) => x.name === portion) || m.portions[0];
    lines.push({ item_id: m.id, name: m.name, portion: p.name, unit_price: p.price, qty: 1, dtype: 'none', dval: '' });
    adding = '';
  }

  async function save() {
    busy = true;
    try {
      const r = await api.post(`/bills/${bill.id}/revise`, { ...input, print: true });
      toast(`Bill revised. The old copy is kept.`, 'ok');
      ondone(r);
    } catch (e) {
      fail(e);
    } finally {
      busy = false;
    }
  }
</script>

<Dialog title="Revise bill {bill.number}" wide {onclose}>
  <div class="stack">
    <p class="muted small">Change quantities, remove a wrong charge or fix a discount. The printed copy is <b>kept unchanged</b> and marked "replaced"; a new copy prints as <b>Rev {bill.revision + 1}</b>.{#if bill.status === 'paid'} The earlier payment ({bill.payment_mode?.toUpperCase()}) will need to be recorded again.{/if}</p>
    <div class="card">
      <table class="tbl">
        <thead><tr><th>Item</th><th class="r">Rate</th><th>Qty</th>{#if canDiscount()}<th>Discount</th>{/if}<th class="r">Amount</th></tr></thead>
        <tbody>
          {#each lines as l, i}
            <tr class:gone={l.qty === 0}>
              <td>{l.name}{#if l.portion}<span class="muted"> · {l.portion}</span>{/if}{#if l.item_id}<span class="badge ok">new</span>{/if}</td>
              <td class="r num">{rupees(l.unit_price)}</td>
              <td>
                <div class="qty">
                  <button class="step" title="One less" onclick={() => (l.qty = Math.max(0, l.qty - 1))}><Icon name="minus" size={14} /></button>
                  <span class="num">{l.qty}</span>
                  <button class="step" title="One more" onclick={() => l.qty++}><Icon name="plus" size={14} /></button>
                </div>
              </td>
              {#if canDiscount()}
                <td>
                  <div class="row">
                    <select class="field" style="width:72px" bind:value={l.dtype} title="Discount type">
                      <option value="none">—</option><option value="percent">%</option><option value="amount">₹</option>
                    </select>
                    {#if l.dtype !== 'none'}<input class="field num" style="width:70px" bind:value={l.dval} inputmode="decimal" />{/if}
                  </div>
                </td>
              {/if}
              <td class="r num">{rupees(l.unit_price * l.qty)}</td>
            </tr>
          {/each}
        </tbody>
      </table>
    </div>
    <div class="row wrap">
      <select class="field grow" bind:value={adding} title="Add an item that was missed">
        <option value="">Add an item that was missed…</option>
        {#each menu as m}
          {#each m.portions as p}<option value={`${m.id}|${p.name}`}>{m.name}{p.name ? ' · ' + p.name : ''} — {rupees(p.price)}</option>{/each}
        {/each}
      </select>
      <button class="btn" disabled={!adding} onclick={addItem}><Icon name="plus" />Add</button>
    </div>
    <div class="grid2">
      {#if canDiscount()}
        <div class="lbl"><span>Discount on the whole bill</span>
          <div class="row">
            <div class="seg">
              <button class:on={billDisc.type === 'none'} onclick={() => (billDisc.type = 'none')}>None</button>
              <button class:on={billDisc.type === 'percent'} onclick={() => (billDisc.type = 'percent')}>%</button>
              <button class:on={billDisc.type === 'amount'} onclick={() => (billDisc.type = 'amount')}>₹</button>
            </div>
            {#if billDisc.type !== 'none'}<input class="field num" style="width:90px" bind:value={billDisc.val} inputmode="decimal" />{/if}
          </div>
        </div>
      {/if}
      {#if bill.service_charge > 0 || app.settings?.features?.service_charge_enabled}
        <Switch bind:checked={sc} label="Service charge" hint="Switch off to remove it" />
      {/if}
    </div>
    <label class="lbl"><span>Reason for the change (printed on the new copy and kept in the activity log)</span>
      <input class="field" bind:value={reason} placeholder="e.g. Service charge removed at guest's request" maxlength="200" /></label>
    {#if preview}
      <div class="card compare">
        <div><span class="muted small">Printed copy</span><b class="num">{rupees(bill.total)}</b></div>
        <Icon name="chevron" />
        <div><span class="muted small">Revised copy</span><b class="num">{rupees(preview.total)}</b></div>
        <div class="grow right small {preview.total < bill.total ? 'ok' : preview.total > bill.total ? 'warn' : 'muted'}">
          {#if preview.total === bill.total}No change in total{:else}{preview.total < bill.total ? 'Less' : 'More'} by {rupees(Math.abs(bill.total - preview.total))}{/if}
        </div>
      </div>
    {/if}
  </div>
  {#snippet footer()}
    <button class="btn" onclick={onclose}>Cancel</button>
    <button class="btn primary" disabled={busy || reason.trim().length < 3 || !lines.some((l) => l.qty > 0)} onclick={save}><Icon name="print" />Save & print revised bill</button>
  {/snippet}
</Dialog>

<style>
  tr.gone td {
    opacity: 0.45;
    text-decoration: line-through;
  }
  .qty {
    display: inline-flex;
    align-items: center;
    gap: 2px;
    background: var(--surface-2);
    border-radius: 999px;
    padding: 2px;
  }
  .qty .num {
    min-width: 24px;
    text-align: center;
    font-weight: 600;
  }
  .step {
    width: 26px;
    height: 26px;
    border-radius: 50%;
    border: none;
    background: var(--surface);
    display: grid;
    place-items: center;
    cursor: pointer;
    box-shadow: var(--shadow-card);
  }
  .compare {
    display: flex;
    align-items: center;
    gap: 16px;
    padding: 12px 16px;
    background: var(--surface-2);
  }
  .compare > div:not(.grow) {
    display: flex;
    flex-direction: column;
  }
  .compare b {
    font-size: 1.3em;
  }
  .ok {
    color: var(--ok);
  }
  .warn {
    color: var(--warn);
  }
</style>
