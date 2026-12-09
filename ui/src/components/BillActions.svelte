<script lang="ts">
  // Everything you can do with a finished bill: take payment (with the UPI
  // QR on screen), reprint, PDF, email, WhatsApp, cancel.
  import { api } from '../lib/api';
  import { app, toast, fail, isOwner } from '../lib/app.svelte';
  import { rupees } from '../lib/format';
  import { printReceipt } from '../lib/print';
  import Icon from './Icon.svelte';
  import Dialog from './Dialog.svelte';

  let { bill = $bindable(), onchange }: { bill: any; onchange?: () => void } = $props();

  let upi = $state<any>(null);
  let busy = $state('');
  let ask = $state<'' | 'email' | 'whatsapp' | 'cancel' | 'upiref'>('');
  let email = $state('');
  let phone = $state('');
  let reason = $state('');
  let upiRef = $state('');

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
    act('print', async () => {
      const r = await api.post(`/bills/${bill.id}/print`);
      handlePrint(r);
    });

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
    <div class="small muted">Bill {bill.number} · Table {bill.table_name}</div>
    <div class="total num">{rupees(bill.total)}</div>
    {#if bill.status === 'paid'}
      <span class="badge ok"><Icon name="check" size={14} />Paid · {bill.payment_mode?.toUpperCase()}{bill.payment_ref ? ' · ' + bill.payment_ref : ''}</span>
    {:else if bill.status === 'cancelled'}
      <span class="badge danger">Cancelled · {bill.cancel_reason}</span>
    {:else}
      <span class="badge warn">Not paid yet</span>
    {/if}
  </div>

  {#if bill.status === 'unpaid'}
    {#if upi}
      <div class="upi">
        <div class="qr">{@html upi.svg}</div>
        <div class="small muted center">Customer scans with any UPI app · {upi.vpa}</div>
      </div>
    {/if}
    <div class="section-title" style="margin-top:4px">Payment received by</div>
    <div class="paygrid">
      <button class="btn big" disabled={!!busy} onclick={() => pay('cash')}><Icon name="cash" />Cash</button>
      <button class="btn big" disabled={!!busy} onclick={() => (ask = 'upiref')}><Icon name="upi" />UPI</button>
      <button class="btn big" disabled={!!busy} onclick={() => pay('card')}><Icon name="card" />Card</button>
    </div>
  {/if}

  <div class="section-title" style="margin-top:4px">Share</div>
  <div class="row wrap">
    <button class="btn" disabled={!!busy} onclick={reprint}><Icon name="print" />Print again</button>
    <button class="btn" disabled={!!busy} onclick={pdf}><Icon name="pdf" />{app.local ? 'Save PDF' : 'Download PDF'}</button>
    {#if app.settings?.email?.enabled}
      <button class="btn" disabled={!!busy} onclick={() => ((email = ''), (ask = 'email'))}><Icon name="mail" />Email</button>
    {/if}
    <button class="btn" disabled={!!busy} onclick={() => ((phone = bill.customer_phone || ''), (ask = 'whatsapp'))}><Icon name="whatsapp" />WhatsApp</button>
    {#if isOwner() && bill.status !== 'cancelled'}
      <button class="btn danger" disabled={!!busy} onclick={() => ((reason = ''), (ask = 'cancel'))}><Icon name="cancel" />Cancel bill</button>
    {/if}
  </div>
</div>

{#if ask === 'upiref'}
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
  .paygrid {
    display: grid;
    grid-template-columns: repeat(3, 1fr);
    gap: 8px;
  }
</style>
