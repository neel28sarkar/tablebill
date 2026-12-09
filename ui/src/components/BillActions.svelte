<script lang="ts">
  // Everything you can do with a finished bill: take payment (with the UPI
  // QR on screen), reprint, PDF, email, WhatsApp, cancel.
  import { api } from '../lib/api';
  import { app, toast, fail, isOwner, withPreview } from '../lib/app.svelte';
  import { rupees, toPaise, dateTime } from '../lib/format';
  import { printReceipt } from '../lib/print';
  import Icon from './Icon.svelte';
  import Dialog from './Dialog.svelte';
  import ReviseBill from './ReviseBill.svelte';

  let { bill = $bindable(), onchange, onopen }: { bill: any; onchange?: () => void; onopen?: (id: number) => void } = $props();

  // Copies, credit notes and whether this bill can be revised now.
  let info = $state<any>(null);
  $effect(() => {
    bill.id;
    bill.status;
    api.get(`/bills/${bill.id}/versions`).then((v) => (info = v)).catch(() => {});
  });
  const isOld = $derived(!!bill.superseded_by);
  let revising = $state(false);
  let cn = $state<{ amount: string; reason: string; mode: string } | null>(null);
  const credited = $derived((info?.credit_notes || []).reduce((a: number, c: any) => a + c.total, 0));

  let upi = $state<any>(null);
  let busy = $state('');
  let ask = $state<'' | 'email' | 'whatsapp' | 'cancel' | 'upiref'>('');
  let email = $state('');
  let phone = $state('');
  let reason = $state('');
  let upiRef = $state('');

  // Split payment: several parts (e.g. cash + UPI) that add up to the bill.
  const MODES = [
    ['cash', 'Cash'],
    ['upi', 'UPI'],
    ['card', 'Card'],
    ['online', 'Online'],
    ['other', 'Other'],
  ];
  let split = $state<{ mode: string; amount: string; reference: string }[] | null>(null);
  let people = $state(2);
  const splitPaid = $derived(split ? split.reduce((a, p) => a + (toPaise(p.amount || '0') ?? 0), 0) : 0);
  const splitLeft = $derived(bill.total - splitPaid);
  function openSplit() {
    people = 2;
    split = [
      { mode: 'cash', amount: '', reference: '' },
      { mode: 'upi', amount: '', reference: '' },
    ];
  }
  /** Share the bill equally; the last person pays any odd paise. */
  function equally(n: number) {
    n = Math.max(2, Math.min(10, n));
    const each = Math.floor(bill.total / n / 100) * 100;
    split = Array.from({ length: n }, (_, i) => ({
      mode: split?.[i]?.mode || (i % 2 ? 'upi' : 'cash'),
      amount: ((i === n - 1 ? bill.total - each * (n - 1) : each) / 100).toFixed(2),
      reference: '',
    }));
  }
  function fillLast() {
    if (!split || !split.length) return;
    const others = split.slice(0, -1).reduce((a, p) => a + (toPaise(p.amount || '0') ?? 0), 0);
    split[split.length - 1].amount = (Math.max(0, bill.total - others) / 100).toFixed(2);
  }
  const paySplit = () =>
    act('pay', async () => {
      const parts = split!
        .filter((p) => (toPaise(p.amount || '0') ?? 0) > 0)
        .map((p) => ({ mode: p.mode, amount: toPaise(p.amount)!, reference: p.reference }));
      bill = await api.post(`/bills/${bill.id}/pay-split`, { parts });
      toast(`Bill ${bill.number} paid in ${parts.length} parts`, 'ok');
      split = null;
      onchange?.();
    });
  const modeName = (m: string) => MODES.find((x) => x[0] === m)?.[1] || m;
  const paidText = $derived(
    (bill.payments || []).length > 1
      ? bill.payments.map((p: any) => `${modeName(p.mode)} ${rupees(p.amount)}`).join(' + ')
      : modeName(bill.payment_mode || '') + (bill.payment_ref ? ' · ' + bill.payment_ref : ''),
  );
  const place = $derived(
    bill.source ? bill.table_name : bill.order_kind === 'takeaway' ? bill.table_name : 'Table ' + bill.table_name,
  );

  $effect(() => {
    upi = null;
    if (bill?.status === 'unpaid' && app.settings?.upi?.enabled && app.settings?.upi?.vpa) {
      api.get('/bills/' + bill.id + '/upi').then((u) => (upi = u)).catch(() => {});
    }
  });

  async function act(name: string, fn: () => Promise<void>) {
    busy = name;
    try {
      await fn();
    } catch (e) {
      fail(e);
    } finally {
      busy = '';
    }
  }

  const pay = (mode: string, reference = '') =>
    act('pay', async () => {
      bill = await api.post(`/bills/${bill.id}/pay`, { mode, reference: reference || null });
      toast(`Bill ${bill.number} paid by ${mode.toUpperCase()}`, 'ok');
      ask = '';
      onchange?.();
    });

  const reprint = () =>
    withPreview(`Bill ${bill.number}`, () => api.get(`/bills/${bill.id}/receipt`), () =>
      act('print', async () => {
        const r = await api.post(`/bills/${bill.id}/print`);
        handlePrint(r);
      }),
    );

  export function handlePrint(r: any) {
    if (r?.printed) toast('Sent to printer', 'ok');
    if (r?.error) toast(r.error, 'error', 7000);
    if (r?.dialog) printReceipt(r.dialog);
  }

  const pdf = () =>
    act('pdf', async () => {
      if (app.local) {
        const r = await api.post(`/bills/${bill.id}/save-pdf`);
        toast('PDF saved in Documents › TableBill › Bills', 'ok', 5000);
        void r;
      } else {
        const blob = await api.blob(`/bills/${bill.id}/pdf`);
        const a = document.createElement('a');
        a.href = URL.createObjectURL(blob);
        a.download = `${new Date().toISOString().slice(0, 10)}_Bill_${bill.number.replace(/[^\w-]/g, '-')}.pdf`;
        a.click();
        setTimeout(() => URL.revokeObjectURL(a.href), 5000);
      }
    });

  const sendEmail = () =>
    act('email', async () => {
      await api.post(`/bills/${bill.id}/email`, { to: email });
      toast('Bill emailed to ' + email, 'ok');
      ask = '';
    });

  const sendWhatsapp = () =>
    act('wa', async () => {
      const r = await api.post(`/bills/${bill.id}/share`, { channel: 'whatsapp', phone });
      ask = '';
      if (r.handled_by_extension) return toast('Sent by your WhatsApp extension', 'ok');
      if (app.local) await api.post('/system/open', { url: r.whatsapp_url });
      else window.open(r.whatsapp_url, '_blank', 'noopener');
    });

  function revised(r: any) {
    revising = false;
    bill = r.bill;
    handlePrint(r.print);
    onchange?.();
  }
  const makeCreditNote = () =>
    act('cn', async () => {
      const amount = toPaise(cn!.amount);
      if (!amount) throw new Error('Enter the amount to give back');
      const r = await api.post(`/bills/${bill.id}/credit-notes`, { amount, reason: cn!.reason, refund_mode: cn!.mode });
      toast(`Credit note ${r.credit_note.number} made`, 'ok');
      handlePrint(r.print);
      cn = null;
      info = await api.get(`/bills/${bill.id}/versions`);
      onchange?.();
    });

  const cancel = () =>
    act('cancel', async () => {
      bill = await api.post(`/bills/${bill.id}/cancel`, { reason });
      toast(`Bill ${bill.number} cancelled`, 'ok');
      ask = '';
      onchange?.();
    });
</script>

<div class="stack">
  <div class="total-card">
    <div class="small muted">Bill {bill.number}{bill.revision ? ` (Rev ${bill.revision})` : ''} · {place}{bill.split_part ? ` · split bill ${bill.split_part}` : ''}</div>
    <div class="total num">{rupees(bill.total)}</div>
    {#if bill.status === 'paid'}
      <span class="badge ok"><Icon name="check" size={14} />Paid · {paidText}</span>
    {:else if bill.status === 'cancelled'}
      <span class="badge danger">Cancelled · {bill.cancel_reason}</span>
    {:else}
      <span class="badge warn">Not paid yet</span>
    {/if}
  </div>

  {#if isOld}
    <div class="note warnnote">
      This is an <b>old copy</b>, kept for your records. It was replaced{#if info} by Rev {info.versions[info.versions.length - 1].revision}{/if}.
      {#if onopen && info}<button class="btn" onclick={() => onopen(info.versions[info.versions.length - 1].id)}>Open the latest copy</button>{/if}
    </div>
  {:else if bill.revision > 0}
    <div class="note small">Revised {dateTime(bill.revised_at)} — {bill.revise_reason}</div>
  {/if}

  {#if bill.status === 'unpaid' && !isOld}
    {#if upi}
      <div class="upi">
        <div class="qr">{@html upi.svg}</div>
        <div class="small muted center">Customer scans with any UPI app · {upi.vpa}</div>
      </div>
    {/if}
    <div class="section-title" style="margin-top:4px">Payment received by</div>
    {#if bill.source}
      <button class="btn primary big" disabled={!!busy} title="The customer paid {bill.source} in the app" onclick={() => pay('online', `${bill.source} #${bill.source_ref}`)}><Icon name="check" />Paid online to {bill.source}</button>
    {/if}
    <div class="paygrid">
      <button class="btn big" disabled={!!busy} onclick={() => pay('cash')}><Icon name="cash" />Cash</button>
      <button class="btn big" disabled={!!busy} onclick={() => (ask = 'upiref')}><Icon name="upi" />UPI</button>
      <button class="btn big" disabled={!!busy} onclick={() => pay('card')}><Icon name="card" />Card</button>
    </div>
    {#if app.settings?.features?.split_bills !== false && bill.total > 0}
      <button class="btn" disabled={!!busy} title="Part cash, part UPI — or each guest pays a share" onclick={openSplit}><Icon name="split" />Split payment</button>
    {/if}
  {/if}

  {#if info?.credit_notes?.length}
    <div class="section-title" style="margin-top:4px">Credit notes</div>
    <div class="list small">
      {#each info.credit_notes as c}
        <div class="item"><span class="mono">{c.number}</span><span class="grow muted">{c.reason}</span><b class="num">−{rupees(c.total)}</b></div>
      {/each}
    </div>
  {/if}

  {#if !isOld && bill.status !== 'cancelled'}
    <div class="section-title" style="margin-top:4px">Correct this bill</div>
    <div class="row wrap">
      <button class="btn" disabled={!!busy || !!info?.revise_blocker} title={info?.revise_blocker || 'Fix a wrong charge. The printed copy is kept.'} onclick={() => (revising = true)}><Icon name="edit" />Revise bill</button>
      {#if isOwner() && bill.status === 'paid'}
        <button class="btn" disabled={!!busy || credited >= bill.total} title="Give money back after the bill went to accounting" onclick={() => (cn = { amount: '', reason: '', mode: bill.payment_mode || 'cash' })}><Icon name="cash" />Credit note</button>
      {/if}
    </div>
    {#if info?.revise_blocker}<p class="hint">{info.revise_blocker}.</p>{/if}
  {/if}

  <div class="section-title" style="margin-top:4px">Share</div>
  <div class="row wrap">
    <button class="btn" disabled={!!busy} onclick={reprint}><Icon name="print" />Print again</button>
    <button class="btn" disabled={!!busy} onclick={pdf}><Icon name="pdf" />{app.local ? 'Save PDF' : 'Download PDF'}</button>
    {#if app.settings?.email?.enabled}
      <button class="btn" disabled={!!busy} onclick={() => ((email = ''), (ask = 'email'))}><Icon name="mail" />Email</button>
    {/if}
    <button class="btn" disabled={!!busy} onclick={() => ((phone = bill.customer_phone || ''), (ask = 'whatsapp'))}><Icon name="whatsapp" />WhatsApp</button>
    {#if isOwner() && bill.status !== 'cancelled' && !isOld}
      <button class="btn danger" disabled={!!busy} title="Cancel the bill (kept in records, left out of sales)" onclick={() => ((reason = ''), (ask = 'cancel'))}><Icon name="cancel" />Cancel bill</button>
    {/if}
  </div>
</div>

{#if revising}
  <ReviseBill {bill} onclose={() => (revising = false)} ondone={revised} />
{/if}

{#if cn}
  <Dialog title="Credit note for bill {bill.number}" onclose={() => (cn = null)}>
    <div class="stack">
      <p class="muted small">Gives money back to the customer without changing the bill. It gets its own number (CN/…), prints for signature, and goes to accounting. Up to {rupees(bill.total - credited)} can be given.</p>
      <div class="grid2">
        <label class="lbl"><span>Amount to give back (₹)</span><input class="field num" inputmode="decimal" bind:value={cn.amount} /></label>
        <div class="lbl"><span>Given back by</span>
          <div class="seg">{#each ['cash', 'upi', 'card'] as m}<button class:on={cn.mode === m} onclick={() => (cn!.mode = m)}>{m.toUpperCase()}</button>{/each}</div>
        </div>
      </div>
      <label class="lbl"><span>Reason</span><input class="field" bind:value={cn.reason} placeholder="e.g. Charged for an item not served" /></label>
    </div>
    {#snippet footer()}
      <button class="btn" onclick={() => (cn = null)}>Cancel</button>
      <button class="btn primary" disabled={!!busy || !cn || cn.reason.trim().length < 3 || !cn.amount} onclick={makeCreditNote}><Icon name="print" />Make & print credit note</button>
    {/snippet}
  </Dialog>
{/if}

{#if split}
  <Dialog title="Split payment · {rupees(bill.total)}" onclose={() => (split = null)}>
    <div class="stack">
      <div class="row wrap">
        <span class="muted">Split equally between</span>
        <div class="qty">
          <button class="step" onclick={() => (people = Math.max(2, people - 1))} aria-label="Fewer"><Icon name="minus" size={15} /></button>
          <span class="num">{people}</span>
          <button class="step" onclick={() => (people = Math.min(10, people + 1))} aria-label="More"><Icon name="plus" size={15} /></button>
        </div>
        <button class="btn" onclick={() => equally(people)}>Share equally</button>
      </div>
      {#each split as p, i}
        <div class="part">
          <select class="field" bind:value={p.mode} aria-label="Paid by">
            {#each MODES as m}<option value={m[0]}>{m[1]}</option>{/each}
          </select>
          <input class="field num" inputmode="decimal" placeholder="₹" bind:value={p.amount} aria-label="Amount" />
          {#if p.mode === 'upi' || p.mode === 'card'}
            <input class="field mono" placeholder="Ref (optional)" bind:value={p.reference} maxlength="40" />
          {:else}<span></span>{/if}
          <button class="btn ghost icon" title="Remove this part" disabled={split.length <= 1} onclick={() => split!.splice(i, 1)}><Icon name="cancel" size={16} /></button>
        </div>
      {/each}
      <div class="row wrap">
        <button class="btn" disabled={split.length >= 10} onclick={() => split!.push({ mode: 'cash', amount: '', reference: '' })}><Icon name="plus" />Add a part</button>
        <button class="btn" onclick={fillLast} title="Put what is left in the last part">Fill the rest</button>
        <span class="spacer"></span>
        <b class="num" style="color:{splitLeft === 0 ? 'var(--ok)' : 'var(--warn)'}">
          {splitLeft === 0 ? 'Adds up ✓' : splitLeft > 0 ? `${rupees(splitLeft)} left` : `${rupees(-splitLeft)} too much`}
        </b>
      </div>
    </div>
    {#snippet footer()}
      <button class="btn" onclick={() => (split = null)}>Back</button>
      <button class="btn primary" disabled={!!busy || splitLeft !== 0} onclick={paySplit}>Mark paid</button>
    {/snippet}
  </Dialog>
{:else if ask === 'upiref'}
  <Dialog title="UPI payment" onclose={() => (ask = '')}>
    <p class="muted">Check the payment arrived in your UPI app, then mark it paid. The reference (UTR) is optional.</p>
    <label class="lbl"><span>UPI reference / UTR (optional)</span><input class="field mono" bind:value={upiRef} maxlength="40" /></label>
    {#snippet footer()}
      <button class="btn" onclick={() => (ask = '')}>Back</button>
      <button class="btn primary" disabled={!!busy} onclick={() => pay('upi', upiRef)}>Mark paid</button>
    {/snippet}
  </Dialog>
{:else if ask === 'email'}
  <Dialog title="Email the bill" onclose={() => (ask = '')}>
    <label class="lbl"><span>Customer's email</span><input class="field" type="email" bind:value={email} placeholder="name@example.com" /></label>
    {#snippet footer()}
      <button class="btn" onclick={() => (ask = '')}>Back</button>
      <button class="btn primary" disabled={!email.includes('@') || !!busy} onclick={sendEmail}>{busy ? 'Sending…' : 'Send'}</button>
    {/snippet}
  </Dialog>
{:else if ask === 'whatsapp'}
  <Dialog title="Send on WhatsApp" onclose={() => (ask = '')}>
    <label class="lbl"><span>Customer's mobile number</span><input class="field num" inputmode="tel" bind:value={phone} placeholder="10-digit mobile" /></label>
    <p class="hint">WhatsApp opens with the bill ready to send. Leave blank to choose the contact in WhatsApp.</p>
    {#snippet footer()}
      <button class="btn" onclick={() => (ask = '')}>Back</button>
      <button class="btn primary" disabled={!!busy} onclick={sendWhatsapp}>Open WhatsApp</button>
    {/snippet}
  </Dialog>
{:else if ask === 'cancel'}
  <Dialog title="Cancel bill {bill.number}?" onclose={() => (ask = '')}>
    <p>The bill stays in your records marked <b>Cancelled</b> and is left out of sales. This cannot be undone.</p>
    <label class="lbl"><span>Reason</span><input class="field" bind:value={reason} placeholder="e.g. wrong table, customer complaint" /></label>
    {#snippet footer()}
      <button class="btn" onclick={() => (ask = '')}>Keep bill</button>
      <button class="btn danger solid" disabled={reason.trim().length < 3 || !!busy} onclick={cancel}>Cancel bill</button>
    {/snippet}
  </Dialog>
{/if}

<style>
  .total-card {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 6px;
    padding: 8px 0 4px;
  }
  .total {
    font-size: 2.4em;
    font-weight: 700;
    font-family: var(--font-display);
    letter-spacing: -0.02em;
  }
  .upi {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 6px;
  }
  .qr {
    width: 180px;
    background: #fff;
    padding: 6px;
    border-radius: var(--r-lg);
    box-shadow: var(--shadow-card);
  }
  .qr :global(svg) {
    width: 100%;
    height: auto;
    display: block;
  }
  .note {
    padding: 10px 12px;
    border-radius: var(--r-md);
    background: var(--surface-2);
    display: flex;
    gap: 10px;
    align-items: center;
    flex-wrap: wrap;
  }
  .warnnote {
    background: var(--warn-bg);
    color: var(--warn);
  }
  .part {
    display: grid;
    grid-template-columns: 110px 1fr 1fr auto;
    gap: 6px;
    align-items: center;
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
    min-width: 26px;
    text-align: center;
    font-weight: 600;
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
  .paygrid {
    display: grid;
    grid-template-columns: repeat(3, 1fr);
    gap: 8px;
  }
</style>
