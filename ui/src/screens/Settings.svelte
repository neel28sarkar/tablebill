<script lang="ts">
  import { api } from '../lib/api';
  import { app, go, toast, fail, isOwner, loadSettings } from '../lib/app.svelte';
  import { applyAppearance } from '../lib/theme';
  import { bpLabel, toBp, dateTime, gstinProblem } from '../lib/format';
  import { readQrFromFile, qrSvg } from '../lib/qr';
  import { printReceipt } from '../lib/print';
  import Icon from '../components/Icon.svelte';
  import Switch from '../components/Switch.svelte';
  import Dialog from '../components/Dialog.svelte';
  import FolderPicker from '../components/FolderPicker.svelte';

  let { tab }: { tab: string } = $props();

  const ownerTabs = [
    ['restaurant', 'Restaurant', 'store'],
    ['tables', 'Tables', 'tables'],
    ['bill', 'Bill, tax & discounts', 'percent'],
    ['payments', 'UPI payments', 'upi'],
    ['printing', 'Printing', 'print'],
    ['accounting', 'Accounting (Tally)', 'reports'],
    ['devices', 'Waiter phones & kitchen', 'phone'],
    ['email', 'Email', 'mail'],
    ['people', 'People & PINs', 'people'],
    ['appearance', 'Appearance', 'palette'],
    ['security', 'Backup & security', 'backup'],
    ['extensions', 'Extensions', 'plug'],
    ['about', 'About', 'info'],
  ];
  const staffTabs = [
    ['people', 'My PIN', 'people'],
    ['appearance', 'Appearance', 'palette'],
    ['about', 'About', 'info'],
  ];
  const tabs = $derived(isOwner() ? ownerTabs : staffTabs);
  const current = $derived(tabs.some((t) => t[0] === tab) ? tab : tabs[0][0]);

  // Working copy of settings; Save writes it back.
  let s = $state<any>(JSON.parse(JSON.stringify(app.settings)));
  let saving = $state(false);
  const dirty = $derived(JSON.stringify(s) !== JSON.stringify(app.settings));
  let gstPct = $state(bpLabel(app.settings.features.gst_rate_bp));
  let scPct = $state(bpLabel(app.settings.features.service_charge_bp));

  // Example bill number for the current numbering settings.
  const numExample = $derived.by(() => {
    const now = new Date();
    const n = s.numbering;
    let series = '';
    if (n.style === 'monthly') series = `${now.getFullYear()}${String(now.getMonth() + 1).padStart(2, '0')}/`;
    else if (n.style === 'financial_year') {
      const y = now.getMonth() >= 3 ? now.getFullYear() : now.getFullYear() - 1;
      series = `${String(y % 100).padStart(2, '0')}-${String((y + 1) % 100).padStart(2, '0')}/`;
    }
    return `${n.prefix || ''}${series}${'1'.padStart(Math.min(8, Math.max(1, n.digits || 4)), '0')}`;
  });
  async function save() {
    saving = true;
    try {
      s.features.gst_rate_bp = toBp(gstPct) ?? s.features.gst_rate_bp;
      s.features.service_charge_bp = toBp(scPct) ?? s.features.service_charge_bp;
      app.settings = await api.put('/settings', s);
      s = JSON.parse(JSON.stringify(app.settings));
      applyAppearance(app.settings.appearance);
      toast('Settings saved', 'ok');
      // Phone access may have been switched on/off: refresh addresses shortly.
      setTimeout(refreshStatus, 1500);
    } catch (e) {
      fail(e);
    } finally {
      saving = false;
    }
  }
  function revert() {
    s = JSON.parse(JSON.stringify(app.settings));
    applyAppearance(app.settings.appearance);
  }

  // ---------- tables ----------
  let tables = $state<any[]>([]);
  let tableEdit = $state<any>(null);
  let bulk = $state({ count: 5, seats: 4, prefix: 'T', section: '' });
  async function loadTables() {
    tables = await api.get('/tables?all=1');
  }
  async function saveTable() {
    try {
      await api.post('/tables', tableEdit);
      tableEdit = null;
      loadTables();
    } catch (e) {
      fail(e);
    }
  }
  async function deleteTable() {
    try {
      await api.del('/tables/' + tableEdit.id);
      tableEdit = null;
      loadTables();
    } catch (e) {
      fail(e);
    }
  }
  async function addBulk() {
    try {
      await api.post('/tables/bulk', bulk);
      toast(`${bulk.count} tables added`, 'ok');
      loadTables();
    } catch (e) {
      fail(e);
    }
  }

  // ---------- UPI ----------
  let qrMsg = $state('');
  async function scan(e: Event) {
    const f = (e.target as HTMLInputElement).files?.[0];
    if (!f) return;
    qrMsg = 'Reading…';
    const text = await readQrFromFile(f);
    if (!text) return (qrMsg = 'No QR code found. Try a clearer picture, or type the UPI ID.');
    try {
      const r = await api.post('/upi/parse', { text });
      s.upi.vpa = r.vpa;
      if (r.payee_name && !s.upi.payee_name) s.upi.payee_name = r.payee_name;
      qrMsg = 'Found ' + r.vpa + '. Press Save.';
    } catch (err: any) {
      qrMsg = err.message;
    }
  }

  // ---------- printing ----------
  let printers = $state<string[]>([]);
  let serialPorts = $state<{ port: string; label: string; kind: string }[]>([]);
  let serialLoading = $state(false);
  async function loadSerial() {
    serialLoading = true;
    try {
      serialPorts = await api.get('/printers/serial');
    } catch {
    } finally {
      serialLoading = false;
    }
  }
  let paperCustom = $state(![58, 80].includes(app.settings.printing.paper_width_mm));
  async function loadPrinters() {
    try {
      printers = await api.get('/printers');
    } catch {}
    loadSerial();
  }
  async function testPrint(target: any) {
    try {
      const r = await api.post('/printers/test', { target });
      if (r.printed) toast('Test page sent', 'ok');
      if (r.error) toast(r.error, 'error', 7000);
      if (r.dialog) printReceipt(r.dialog);
    } catch (e) {
      fail(e);
    }
  }

  // ---------- folders ----------
  let picking = $state<'' | 'backup' | 'export' | 'data'>('');

  // ---------- people ----------
  let users = $state<any[]>([]);
  let userEdit = $state<any>(null);
  let pinChange = $state({ old_pin: '', new_pin: '' });
  async function loadUsers() {
    if (isOwner()) users = await api.get('/users');
  }
  async function saveUser() {
    try {
      await api.post('/users', { ...userEdit, pin: userEdit.pin || null });
      userEdit = null;
      loadUsers();
      toast('Saved', 'ok');
    } catch (e) {
      fail(e);
    }
  }
  async function changePin() {
    try {
      await api.post('/me/pin', pinChange);
      pinChange = { old_pin: '', new_pin: '' };
      toast('PIN changed', 'ok');
    } catch (e) {
      fail(e);
    }
  }

  // ---------- security ----------
  let backups = $state<any>(null);
  let audit = $state<any[]>([]);
  let keyPin = $state('');
  let shownKey = $state('');
  let restoreName = $state<string | null>(null);
  // Where the live data is kept (this computer only).
  let dataFolder = $state<{ current: string; standard: string; chosen: boolean; fixed: boolean } | null>(null);
  let moveTo = $state<string | null>(null);
  let moving = $state(false);
  async function loadSecurity() {
    [backups, audit] = await Promise.all([api.get('/backups'), api.get('/audit?limit=200')]);
    if (app.local) dataFolder = await api.get('/system/data-folder').catch(() => null);
  }
  async function moveData() {
    if (moveTo === null) return;
    moving = true;
    try {
      dataFolder = await api.post('/system/data-folder', { folder: moveTo });
      toast('Data moved. TableBill now keeps it in the new folder.', 'ok');
      moveTo = null;
      loadSecurity();
    } catch (e) {
      fail(e);
    } finally {
      moving = false;
    }
  }
  async function backupNow() {
    try {
      await api.post('/backups');
      toast('Backup saved', 'ok');
      loadSecurity();
    } catch (e) {
      fail(e);
    }
  }
  async function showKey() {
    try {
      shownKey = (await api.post('/recovery-key', { pin: keyPin })).recovery_key;
      keyPin = '';
    } catch (e) {
      fail(e);
    }
  }
  async function restore() {
    try {
      await api.post('/backups/restore', { name: restoreName });
      restoreName = null;
      toast('Backup restored', 'ok');
      await loadSettings();
      s = JSON.parse(JSON.stringify(app.settings));
      loadSecurity();
    } catch (e) {
      fail(e);
    }
  }

  // ---------- extensions ----------
  let catalog = $state<any>(null);
  let tokens = $state<any[]>([]);
  let hooks = $state<any[]>([]);
  let newToken = $state<any>(null);
  let newHook = $state<any>(null);
  let secret = $state<{ title: string; value: string } | null>(null);
  async function loadExt() {
    [catalog, tokens, hooks] = await Promise.all([
      api.get('/extensions/catalog'),
      api.get('/extensions/tokens'),
      api.get('/extensions/webhooks'),
    ]);
  }
  async function createToken() {
    try {
      const r = await api.post('/extensions/tokens', newToken);
      newToken = null;
      secret = { title: 'Extension key', value: r.secret };
      loadExt();
    } catch (e) {
      fail(e);
    }
  }
  async function createHook() {
    try {
      const r = await api.post('/extensions/webhooks', newHook);
      newHook = null;
      secret = { title: 'Webhook signing secret', value: r.secret };
      loadExt();
    } catch (e) {
      fail(e);
    }
  }

  // ---------- phones & certificate ----------
  let devices = $state<any[]>([]);
  async function refreshStatus() {
    try {
      app.status = await api.get('/status');
    } catch {}
  }
  async function loadDevices() {
    await refreshStatus();
    if (app.settings.devices.lan_enabled) devices = await api.get('/devices');
  }
  async function decideDevice(d: any, approve: boolean) {
    if (!approve && d.status === 'approved' && !confirm(`Remove ${d.name}? It will stop working at once and must ask again.`)) return;
    try {
      await api.post(`/devices/${d.id}/${approve ? 'approve' : 'remove'}`);
      loadDevices();
    } catch (e) {
      fail(e);
    }
  }
  async function replaceCertificate() {
    if (!confirm('Make a new Wi-Fi certificate?\n\nDo this only if you think the old one was copied. Every phone and tablet must then install the new certificate again (the set-up page shows how).')) return;
    try {
      await api.post('/devices/certificate/replace');
      toast('New certificate made. Set up each phone again.', 'ok', 6000);
      setTimeout(loadDevices, 1500);
    } catch (e) {
      fail(e);
    }
  }
  function onLive(e: Event) {
    const ev = (e as CustomEvent).detail?.event as string;
    if (current === 'devices' && ev?.startsWith('device.')) loadDevices().catch(() => {});
  }
  $effect(() => {
    window.addEventListener('tablebill', onLive);
    return () => window.removeEventListener('tablebill', onLive);
  });
  const ago = (iso: string | null) => (iso ? dateTime(iso) : 'never');

  $effect(() => {
    if (current === 'devices') loadDevices().catch(fail);
    if (current === 'tables') loadTables().catch(fail);
    if (current === 'printing') loadPrinters();
    if (current === 'people') loadUsers().catch(fail);
    if (current === 'security') loadSecurity().catch(fail);
    if (current === 'extensions') loadExt().catch(fail);
  });

  const ADDR_HINT = 'Shown as: City - PIN on one line, State, Country on the next.';
</script>

<div class="layout">
  <aside class="tabs">
    <h2 style="padding:0 12px 12px">Settings</h2>
    {#each tabs as [id, label, icon]}
      <button class="tab" class:on={current === id} onclick={() => go('/settings/' + id)}><Icon name={icon} size={18} />{label}</button>
    {/each}
  </aside>

  <section class="main" data-tour="settings-main">
    <select class="field phone-tabs" value={current} onchange={(e) => go('/settings/' + (e.target as HTMLSelectElement).value)}>
      {#each tabs as [id, label]}<option value={id}>{label}</option>{/each}
    </select>

    {#if current === 'restaurant'}
      <h2>Restaurant</h2>
      <p class="muted">Printed at the top of every bill.</p>
      <div class="card pad stack">
        <label class="lbl"><span>Name</span><input class="field" bind:value={s.business.name} /></label>
        <label class="lbl"><span>Address line 1</span><input class="field" bind:value={s.business.address_line1} /></label>
        <label class="lbl"><span>Address line 2</span><input class="field" bind:value={s.business.address_line2} /></label>
        <div class="grid2">
          <label class="lbl"><span>City / Town</span><input class="field" bind:value={s.business.city} /></label>
          <label class="lbl"><span>PIN code</span><input class="field num" inputmode="numeric" maxlength="6" bind:value={s.business.pin} /></label>
          <label class="lbl"><span>State</span><input class="field" bind:value={s.business.state} /></label>
          <label class="lbl"><span>Country</span><input class="field" bind:value={s.business.country} /></label>
        </div>
        <p class="hint">{ADDR_HINT}</p>
        <div class="grid2">
          <label class="lbl"><span>Phone</span><input class="field" bind:value={s.business.phone} /></label>
          <label class="lbl"><span>Email</span><input class="field" type="email" bind:value={s.business.email} /></label>
          <label class="lbl"><span>GSTIN (optional — only if GST-registered)</span><input class="field mono" maxlength="15" bind:value={s.business.gstin} oninput={() => (s.business.gstin = s.business.gstin.toUpperCase())} />{#if gstinProblem(s.business.gstin)}<span class="hint" style="color:var(--danger)">{gstinProblem(s.business.gstin)}</span>{/if}</label>
          <label class="lbl"><span>FSSAI licence number</span><input class="field mono" maxlength="14" bind:value={s.business.fssai} /></label>
        </div>
        <label class="lbl"><span>Message at the bottom of the bill</span><textarea class="field" rows="2" bind:value={s.business.footer} placeholder="Thank you! Visit again"></textarea></label>
      </div>
    {:else if current === 'tables'}
      <h2>Tables</h2>
      <p class="muted">Each table shows on the Tables screen. Use areas like “AC hall” or “Terrace” to group them.</p>
      <div class="card">
        <table class="tbl">
          <thead><tr><th>Table</th><th>Chairs</th><th>Area</th><th></th></tr></thead>
          <tbody>
            {#each tables as t (t.id)}
              <tr class="click" class:off={!t.active} onclick={() => (tableEdit = { ...t })}>
                <td><b>{t.name}</b>{#if !t.active} <span class="badge">Hidden</span>{/if}</td><td>{t.seats}</td><td class="muted">{t.section || 'Main area'}</td>
                <td class="r"><Icon name="edit" size={15} /></td>
              </tr>
            {/each}
          </tbody>
        </table>
      </div>
      <div class="section-title">Add tables</div>
      <div class="card pad">
        <div class="grid3">
          <label class="lbl"><span>How many</span><input class="field" type="number" min="1" max="200" bind:value={bulk.count} /></label>
          <div class="lbl"><span>Chairs each</span>
            <div class="row" style="gap:6px">
              <div class="seg">
                {#each [2, 4, 6, 8] as n}<button class:on={bulk.seats === n} onclick={() => (bulk.seats = n)}>{n}</button>{/each}
              </div>
              <input class="field" type="number" min="1" max="100" style="width:72px" bind:value={bulk.seats} aria-label="Other number of chairs" />
            </div>
          </div>
          <label class="lbl"><span>Area (optional)</span><input class="field" bind:value={bulk.section} placeholder="e.g. Terrace" /></label>
        </div>
        <div class="row" style="margin-top:12px">
          <label class="lbl" style="width:140px"><span>Name starts with</span><input class="field" bind:value={bulk.prefix} maxlength="6" /></label>
          <span class="spacer"></span>
          <button class="btn" onclick={() => (tableEdit = { id: 0, name: '', seats: 4, section: '', sort: tables.length + 1, active: true })}>Add one…</button>
          <button class="btn primary" onclick={addBulk}><Icon name="plus" />Add {bulk.count} × {bulk.seats}-chair</button>
        </div>
      </div>
    {:else if current === 'bill'}
      <h2>Bill, tax & discounts</h2>
      <p class="muted">Switch on only what you use.</p>
      <div class="section-title">GST</div>
      <div class="card pad stack">
        <Switch bind:checked={s.features.gst_enabled} label="Charge GST" hint="Only for GST-registered businesses (needs your GSTIN). Shown as CGST + SGST. Not registered? Leave it off — bills print as a plain BILL." />
        {#if s.features.gst_enabled}
          <div class="grid2">
            <label class="lbl"><span>GST rate %</span><input class="field num" inputmode="decimal" bind:value={gstPct} /></label>
            <div></div>
          </div>
          <Switch bind:checked={s.features.prices_include_gst} label="Menu prices already include GST" />
          <label class="lbl" style="max-width:320px"><span>Your GSTIN</span>
            <input class="field mono" maxlength="15" bind:value={s.business.gstin} oninput={() => (s.business.gstin = s.business.gstin.toUpperCase())} placeholder="e.g. 27AAPFU0939F1ZV" />
            {#if !s.business.gstin}<span class="hint" style="color:var(--warn)">Needed to charge GST. It is printed on every GST bill, as the law requires.</span>
            {:else if gstinProblem(s.business.gstin)}<span class="hint" style="color:var(--danger)">{gstinProblem(s.business.gstin)}</span>
            {:else}<span class="hint" style="color:var(--ok)">✓ Printed on every GST bill (TAX INVOICE).</span>{/if}
          </label>
        {/if}
      </div>
      <div class="section-title">Service charge</div>
      <div class="card pad stack">
        <Switch bind:checked={s.features.service_charge_enabled} label="Offer service charge" hint="Can be removed on any bill" />
        {#if s.features.service_charge_enabled}
          <div class="grid2"><label class="lbl"><span>Service charge %</span><input class="field num" inputmode="decimal" bind:value={scPct} /></label></div>
          <Switch bind:checked={s.features.service_charge_default_on} label="Add it to new bills automatically" />
        {/if}
      </div>
      <div class="section-title">Discounts</div>
      <div class="card pad stack">
        <Switch bind:checked={s.features.discounts_enabled} label="Allow discounts" hint="On single items and on the whole bill, as % or ₹. Taken off before service charge and GST." />
        {#if s.features.discounts_enabled}
          <Switch bind:checked={s.features.staff_can_discount} label="Staff can give discounts" hint="Otherwise only the owner can. Every discount is recorded in the activity log." />
        {/if}
      </div>
      <div class="section-title">Correcting printed bills</div>
      <div class="card pad stack">
        <div class="lbl"><span>A printed bill can be revised…</span>
          <div class="seg">
            <button class:on={s.features.revise_window === 'before_payment'} onclick={() => (s.features.revise_window = 'before_payment')}>Before payment</button>
            <button class:on={s.features.revise_window === 'same_day'} onclick={() => (s.features.revise_window = 'same_day')}>Same day</button>
            <button class:on={s.features.revise_window === 'until_exported'} onclick={() => (s.features.revise_window = 'until_exported')}>Until sent to Tally</button>
          </div>
          <span class="hint">Revising keeps the printed copy unchanged and prints a new copy marked "Rev 1". After this window, use a credit note.</span>
        </div>
        <Switch bind:checked={s.features.staff_can_revise} label="Staff can revise bills" hint="Otherwise only the owner can. Every revision is recorded in the activity log." />
      </div>
      <div class="section-title">How you serve</div>
      <div class="card pad stack">
        <Switch bind:checked={s.features.dine_in_enabled} label="Tables (dine-in)" hint="Switch off for a counter-only café with no tables." />
        <Switch bind:checked={s.features.takeaway_enabled} label="Takeaway" hint="Orders with no table — each gets a token number for the day (Takeaway #12). No service charge by default." />
        <Switch bind:checked={s.features.split_bills} label="Split bills and payments" hint="Bill some items of a table now and the rest later, or take one bill in parts (cash + UPI, or each guest pays a share)." />
        <Switch bind:checked={s.features.merge_tables} label="Merge tables" hint="Bring another table's order onto this table (a group joins up). The other table is freed." />
        <Switch bind:checked={s.features.reservations} label="Table bookings" hint="Note who is coming when, hold their table, and seat them in one tap when they arrive." />
        <Switch bind:checked={s.features.online_orders} label="Online orders (Swiggy, Zomato…)" hint="Type in orders from the partner apps with their order number; reports show each app's sales and commission." />
        {#if s.features.online_orders}
          <div class="lbl">
            <span>Apps you take orders from</span>
            {#each s.features.online_platforms as pl, i}
              <div class="row">
                <input class="field" style="flex:1" bind:value={pl.name} maxlength="20" placeholder="e.g. Swiggy" />
                <label class="row small" style="gap:4px" title="Commission the app takes, for the report">
                  <input class="field num" style="width:70px" inputmode="decimal" value={bpLabel(pl.commission_bp)} oninput={(e) => (pl.commission_bp = toBp((e.currentTarget as HTMLInputElement).value || '0') ?? pl.commission_bp)} />%
                </label>
                <Switch bind:checked={pl.active} label="" />
                <button class="btn ghost icon" title="Remove" onclick={() => s.features.online_platforms.splice(i, 1)}><Icon name="close" /></button>
              </div>
            {/each}
            <button class="btn ghost" style="align-self:flex-start" disabled={s.features.online_platforms.length >= 10} onclick={() => s.features.online_platforms.push({ name: '', commission_bp: 0, active: true })}><Icon name="plus" />Add an app</button>
            <span class="hint">Commission % is used only to estimate what the app keeps, in reports. Swiggy and Zomato share their order systems only with approved partners, so orders are typed in here — or sent in automatically by a connector (Settings → Extensions, see the guide).</span>
          </div>
        {/if}
      </div>
      <div class="section-title">Day closing</div>
      <div class="card pad stack">
        <Switch bind:checked={s.features.cash_drawer} label="Count the cash drawer" hint="Enter the opening cash and money taken out during the day; when closing, count the drawer and TableBill shows if it is short or extra." />
        <label class="lbl">
          <span>The business day starts at</span>
          <select class="field" style="max-width:200px" bind:value={s.features.day_starts_hour}>
            {#each Array.from({ length: 12 }, (_, h) => h) as h}<option value={h}>{h === 0 ? 'Midnight' : `${h}:00 am`}</option>{/each}
          </select>
          <span class="hint">If you are open past midnight, bills before this hour count towards the evening before. 4 am suits most places.</span>
        </label>
      </div>
      <div class="section-title">Other</div>
      <div class="card pad stack">
        <Switch bind:checked={s.features.kot_enabled} label="Kitchen tickets (KOT)" hint="Send new items to the kitchen before billing" />
        {#if s.features.kot_enabled}
          <Switch bind:checked={s.features.kitchen_screen} label="Kitchen screen" hint="Show KOTs on a tablet or phone in the kitchen; the cook taps Ready and the waiter is told. Set it up under Waiter phones & kitchen." />
          {#if s.features.kitchen_screen}
            <Switch bind:checked={s.features.kot_print} label="Also print KOT slips" hint="Switch off to use only the kitchen screen." />
          {/if}
        {/if}
        <Switch bind:checked={s.features.round_off} label="Round the total to the nearest rupee" />
        <Switch bind:checked={s.features.reports_enabled} label="Reports" />
      </div>
      <div class="section-title">Bill numbers</div>
      <div class="card pad stack">
        <div class="grid2">
          <label class="lbl"><span>Prefix (optional)</span><input class="field mono" maxlength="6" bind:value={s.numbering.prefix} placeholder="e.g. CP/" /></label>
          <label class="lbl"><span>Digits</span><input class="field" type="number" min="1" max="8" bind:value={s.numbering.digits} /></label>
        </div>
        <div class="lbl">
          <span>Count from 1 again</span>
          <div class="seg">
            <button class:on={s.numbering.style === 'monthly'} onclick={() => (s.numbering.style = 'monthly')}>Every month</button>
            <button class:on={s.numbering.style === 'financial_year'} onclick={() => (s.numbering.style = 'financial_year')}>Every 1 April</button>
            <button class:on={s.numbering.style === 'running'} onclick={() => (s.numbering.style = 'running')}>Never</button>
          </div>
        </div>
        <span class="hint">Bills look like <b class="mono">{numExample}</b> ({numExample.length} characters{numExample.length > 16 ? ' — too long: GST allows 16' : ''}). Each number is used once, so a monthly count is fine for GST.</span>
      </div>
    {:else if current === 'payments'}
      <h2>UPI payments</h2>
      <p class="muted">Every bill gets its own QR code with the amount and bill number filled in. The customer scans it with any UPI app.</p>
      <div class="card pad stack">
        <Switch bind:checked={s.upi.enabled} label="Show UPI QR on bills" />
        <label class="lbl">
          <span>Your UPI ID</span>
          <div class="row">
            <input class="field grow" bind:value={s.upi.vpa} placeholder="name@bank" />
            <label class="btn"><Icon name="upi" />Read from QR image<input type="file" accept="image/*" class="hidden" onchange={scan} /></label>
          </div>
          <span class="hint">{qrMsg || 'Upload a photo or screenshot of your shop UPI QR.'}</span>
        </label>
        <div class="lbl"><span>What kind of UPI ID is it?</span>
          <div class="seg">
            <button class:on={!s.upi.merchant} onclick={() => (s.upi.merchant = false)}>Personal</button>
            <button class:on={s.upi.merchant} onclick={() => (s.upi.merchant = true)}>Business / merchant</button>
          </div>
          <span class="hint">{s.upi.merchant
            ? 'Business QR from PhonePe Business, Paytm for Business, BharatPe or your bank. The bill number is also sent as the payment reference, so payments are easy to match in your statement.'
            : 'A UPI ID linked to a personal bank account. TableBill makes a plain QR that personal IDs accept; the bill number goes in the payment note.'}</span>
        </div>
        <label class="lbl"><span>Name shown in the payment app</span><input class="field" bind:value={s.upi.payee_name} placeholder={s.business.name} /></label>
        {#if s.upi.merchant}
          <label class="lbl"><span>Merchant category code (optional)</span><input class="field mono" maxlength="4" bind:value={s.upi.mcc} placeholder="5812 for restaurants" /></label>
        {/if}
        {#if s.upi.vpa}
          <div class="row"><div class="qrprev">{@html qrSvg(`upi://pay?pa=${s.upi.vpa.trim()}&pn=${encodeURIComponent(s.upi.payee_name || s.business.name)}&am=1.00&cu=INR&tn=${encodeURIComponent('TableBill test')}` + (s.upi.merchant ? `&tr=TEST${Date.now() % 100000}` + (/^\d{4}$/.test(s.upi.mcc) ? `&mc=${s.upi.mcc}` : '') : ''))}</div>
            <div class="stack" style="gap:8px"><p class="small muted" style="margin:0">Test QR for ₹1, made exactly like a bill QR. Scan it with a <b>different</b> phone (not the one linked to this UPI ID) and check the right name opens. You can pay the ₹1 to confirm it works end to end.</p>
            {#if app.settings.onboarding?.upi_checked}<span class="badge ok">Checked</span>{:else}<button class="btn" style="align-self:flex-start" onclick={async () => { await api.post('/onboarding/upi_checked'); await loadSettings(); toast('Marked as checked', 'ok'); }}><Icon name="check" />It opened the right account</button>{/if}
            </div></div>
        {/if}
      </div>
    {:else if current === 'printing'}
      <h2>Printing</h2>
      <div class="card pad stack">
        <div class="lbl"><span>Paper width</span>
          <div class="row wrap">
            <div class="seg">
              <button class:on={!paperCustom && s.printing.paper_width_mm === 58} onclick={() => ((paperCustom = false), (s.printing.paper_width_mm = 58))}>58 mm</button>
              <button class:on={!paperCustom && s.printing.paper_width_mm === 80} onclick={() => ((paperCustom = false), (s.printing.paper_width_mm = 80))}>80 mm</button>
              <button class:on={paperCustom} onclick={() => (paperCustom = true)}>Other</button>
            </div>
            {#if paperCustom}<input class="field" type="number" min="40" max="120" style="width:100px" bind:value={s.printing.paper_width_mm} /><span class="muted">mm</span>{/if}
          </div>
        </div>
        <label class="lbl" style="max-width:260px"><span>Characters per line</span>
          <input class="field" type="number" min="0" max="80" bind:value={s.printing.chars_per_line} />
          <span class="hint">0 = automatic ({s.printing.paper_width_mm <= 60 ? 32 : 48} for this paper). Change only if lines wrap or look short.</span>
        </label>
      </div>
      {#each [['bill_printer', 'Bill printer'], ['kitchen_printer', 'Kitchen printer']] as [key, title]}
        {#if key === 'bill_printer' || (s.features.kot_enabled && !s.printing.kitchen_same_as_bill)}
          <div class="section-title">{title}</div>
          <div class="card pad stack">
            <div class="seg">
              <button class:on={s.printing[key].kind === 'dialog'} onclick={() => (s.printing[key].kind = 'dialog')}>Print dialog</button>
              <button class:on={s.printing[key].kind === 'system'} onclick={() => (s.printing[key].kind = 'system')}>USB (installed)</button>
              <button class:on={s.printing[key].kind === 'serial'} onclick={() => ((s.printing[key].kind = 'serial'), loadSerial())}>Bluetooth</button>
              <button class:on={s.printing[key].kind === 'network'} onclick={() => (s.printing[key].kind = 'network')}>Network (LAN / Wi-Fi)</button>
            </div>
            {#if s.printing[key].kind === 'dialog'}
              <p class="hint">Works with any printer. The usual print window opens — choose the receipt printer there. One extra click per bill.</p>
            {:else if s.printing[key].kind === 'system'}
              <label class="lbl"><span>Printer</span>
                <select class="field" bind:value={s.printing[key].name}>
                  <option value="">Choose…</option>
                  {#each printers as p}<option value={p}>{p}</option>{/each}
                </select>
                <span class="hint">Install the printer's driver first (as for any printer). TableBill then prints straight to it — fast, no dialog, and cuts the paper.</span>
              </label>
            {:else if s.printing[key].kind === 'serial'}
              <ol class="steps small">
                <li>Switch the printer on and <b>pair</b> it in this computer's Bluetooth settings (the PIN is usually <b>0000</b> or <b>1234</b>).</li>
                <li>Press <b>Refresh</b> and pick it below, then <b>Print a test page</b>.</li>
              </ol>
              <div class="row" style="gap:8px;align-items:flex-end">
                <label class="lbl grow"><span>Printer</span>
                  <select class="field" bind:value={s.printing[key].name}>
                    <option value="">{serialPorts.length ? 'Choose…' : 'No Bluetooth or USB-serial printer found'}</option>
                    {#each serialPorts as p}<option value={p.port}>{p.label}</option>{/each}
                    {#if s.printing[key].name && !serialPorts.some((p) => p.port === s.printing[key].name)}<option value={s.printing[key].name}>{s.printing[key].name} (not connected now)</option>{/if}
                  </select>
                </label>
                <button class="btn" disabled={serialLoading} onclick={loadSerial}><Icon name="refresh" />Refresh</button>
              </div>
              <label class="lbl" style="max-width:260px"><span>Speed (USB-serial printers only)</span>
                <select class="field" bind:value={s.printing[key].baud}>
                  {#each [9600, 19200, 38400, 57600, 115200] as b}<option value={b}>{b}</option>{/each}
                </select>
                <span class="hint">Bluetooth ignores this. A USB printer that shows up as a COM/serial port is usually 9600 or 115200 — try the other if the test page prints rubbish.</span>
              </label>
              <p class="hint">Also for USB printers that appear as a serial or COM port instead of a printer. Some newer printers work only with their own phone app ("Bluetooth LE") — those can't be reached by computers; choose a printer with "Bluetooth SPP / Classic" or connect it by USB.</p>
            {:else}
              <label class="lbl"><span>Printer address</span><input class="field mono" bind:value={s.printing[key].name} placeholder="192.168.1.50" />
                <span class="hint">Print the printer's self-test page (hold FEED while switching on) to find its IP address.</span></label>
            {/if}
            <div class="row"><span class="spacer"></span><button class="btn" onclick={() => testPrint(s.printing[key])}><Icon name="print" />Print a test page</button></div>
          </div>
        {/if}
      {/each}
      <div class="section-title">Options</div>
      <div class="card pad stack">
        {#if s.features.kot_enabled}<Switch bind:checked={s.printing.kitchen_same_as_bill} label="Kitchen tickets on the bill printer" />{/if}
        <Switch bind:checked={s.printing.print_qr} label="Print UPI QR on bills" />
        <Switch bind:checked={s.printing.preview_before_print} label="Show a preview before printing" hint="See the bill or report on screen first, then press Print. Kitchen tickets always print straight away." />
        <Switch bind:checked={s.printing.show_branding} label="Small “Billing on TableBill” line at the end of bills" hint="Tiny print (6 pt) that helps other restaurants find this free app. Switch off to leave it out." />
        <Switch bind:checked={s.printing.cut_paper} label="Cut the paper after printing" />
        <div class="grid2">
          <label class="lbl"><span>Copies of each bill</span><input class="field" type="number" min="1" max="5" bind:value={s.printing.bill_copies} /></label>
          <label class="lbl"><span>Blank lines before cutting</span><input class="field" type="number" min="0" max="10" bind:value={s.printing.feed_lines} /></label>
        </div>
      </div>
    {:else if current === 'accounting'}
      <h2>Accounting (Tally)</h2>
      <p class="muted">Send bills and credit notes to TallyPrime / Tally.ERP 9 from <b>Reports → Send to accounting</b>. Each bill is sent only once.</p>
      <div class="section-title">Connection</div>
      <div class="card pad stack">
        <div class="grid2">
          <label class="lbl"><span>Tally address</span><input class="field mono" bind:value={s.tally.host} placeholder="127.0.0.1:9000" />
            <span class="hint">Same computer: 127.0.0.1:9000. Tally on another PC: that PC's IP, e.g. 192.168.1.10:9000.</span></label>
          <label class="lbl"><span>Company name in Tally (optional)</span><input class="field" bind:value={s.tally.company} placeholder="The company open in Tally" /></label>
        </div>
        <p class="hint">In TallyPrime: F1 Help → Settings → Connectivity → “TallyPrime acts as” <b>Server</b>, port <b>9000</b>. Or use “Save XML file” and import it in Tally (Import → Transactions) — no connection needed.</p>
      </div>
      <div class="section-title">Vouchers</div>
      <div class="card pad stack">
        <div class="seg">
          <button class:on={s.tally.voucher_mode === 'per_bill'} onclick={() => (s.tally.voucher_mode = 'per_bill')}>One voucher per bill</button>
          <button class:on={s.tally.voucher_mode === 'daily'} onclick={() => (s.tally.voucher_mode = 'daily')}>Daily summary</button>
        </div>
        <span class="hint">{s.tally.voucher_mode === 'daily' ? 'One Sales voucher per day for each payment mode (Cash, UPI, Card). Keeps Tally light for busy cafés.' : 'Every bill becomes its own Sales voucher with the same number. Best for matching GST returns bill by bill.'}</span>
        <div class="grid2">
          <label class="lbl"><span>Sales voucher type</span><input class="field" bind:value={s.tally.sales_voucher_type} /></label>
          <label class="lbl"><span>Credit note voucher type</span><input class="field" bind:value={s.tally.credit_note_voucher_type} /></label>
        </div>
        <Switch bind:checked={s.tally.include_unpaid} label="Also send bills not paid yet" hint="They go to the 'Not paid yet' ledger. Otherwise they wait until paid." />
        <Switch bind:checked={s.tally.include_cancelled} label="Send cancelled bills as cancelled vouchers" hint="Keeps the bill number series complete in Tally." />
      </div>
      <div class="section-title">Ledger names (must match Tally exactly)</div>
      <div class="card pad">
        <div class="grid2">
          {#each [['sales', 'Sales', 'Under Sales Accounts'], ['cgst', 'Output CGST', 'Duties & Taxes'], ['sgst', 'Output SGST', 'Duties & Taxes'], ['service_charge', 'Service charge', 'Income'], ['discount', 'Discount', 'Expense · leave empty to net it off sales'], ['round_off', 'Round off', 'Indirect expense/income'], ['cash', 'Cash payments', 'Cash-in-hand'], ['upi', 'UPI payments', 'Usually your bank account'], ['card', 'Card payments', 'Bank / card settlement'], ['online', 'Online orders (paid to the app)', 'Swiggy / Zomato receivable'], ['other', 'Other payments', ''], ['unpaid', 'Not paid yet', 'Sundry debtors']] as [k, label, hint]}
            <label class="lbl"><span>{label}</span><input class="field" bind:value={s.tally.ledgers[k]} />{#if hint}<span class="hint">{hint}</span>{/if}</label>
          {/each}
        </div>
      </div>
    {:else if current === 'devices'}
      <h2>Waiter phones & kitchen screen</h2>
      <p class="muted">Let staff take orders on Android phones, iPhones and iPads, and show KOTs on a kitchen tablet. Everything stays on this restaurant's Wi-Fi and is <b>encrypted</b> — no internet needed. Each phone is approved by you once, and each person signs in with their own PIN.</p>
      <div class="card pad stack">
        <Switch bind:checked={s.devices.lan_enabled} label="Allow phones and tablets on this Wi-Fi" />
        {#if app.settings.devices.lan_enabled && app.status?.lan_urls?.length}
          <div class="row wrap" style="gap:20px;align-items:flex-start">
            <div class="qrprev big">{@html qrSvg(app.status.lan_urls[0])}</div>
            <div class="stack" style="gap:6px;flex:1;min-width:240px">
              <b>Set up a phone or tablet</b>
              <ol class="steps">
                <li>Scan this code with its camera (or type <span class="mono">{app.status.lan_urls[0]}</span> in Chrome / Safari).</li>
                <li>Install the certificate once — the page shows the steps for Android and iPhone/iPad.</li>
                <li>Tap <b>Ask for approval</b> on the phone, then <b>Approve</b> here.</li>
                <li>Optional: <b>Add to Home screen</b> so it opens like an app.</li>
              </ol>
              {#if app.status.certificate}
                <span>Check code on the phone: <b class="mono">{app.status.certificate.short}</b></span>
              {/if}
              <span class="hint">Use a router <b>Guest</b> Wi-Fi for customers, and keep this Wi-Fi password for staff only.</span>
            </div>
          </div>
        {:else if s.devices.lan_enabled && !app.settings.devices.lan_enabled}
          <p class="hint">Press Save, then the QR code appears here.</p>
        {:else if app.settings.devices.lan_enabled}
          <p class="hint">No Wi-Fi address found. Connect this computer to the restaurant Wi-Fi (or a network cable to the router).</p>
        {/if}
        <p class="hint">Windows may ask once whether to allow TableBill on private networks — choose Allow.</p>
      </div>
      {#if app.settings.devices.lan_enabled}
        <div class="section-title">Phones and tablets</div>
        <div class="card">
          {#if devices.length === 0}
            <p class="pad muted" style="margin:0">No phones yet.</p>
          {:else}
            <div class="list">
              {#each devices as d (d.id)}
                <div class="item">
                  <Icon name="phone" />
                  <div class="grow">
                    <div>{d.name} {#if d.status === 'pending'}<span class="badge warn">Waiting · code {d.code}</span>{/if}</div>
                    <div class="faint small">{d.status === 'approved' ? 'Last used ' + ago(d.last_seen) : 'Asked ' + ago(d.created_at)} · {d.ip}</div>
                  </div>
                  {#if d.status === 'pending'}
                    <button class="btn" onclick={() => decideDevice(d, false)}>Refuse</button>
                    <button class="btn primary" onclick={() => decideDevice(d, true)}>Approve</button>
                  {:else}
                    <button class="btn danger" onclick={() => decideDevice(d, false)}>Remove</button>
                  {/if}
                </div>
              {/each}
            </div>
          {/if}
        </div>
        <p class="hint">Lost a phone or a staff member left? Remove the phone here — it stops working at once. Also change that person's PIN under People & PINs.</p>
        <div class="section-title">Kitchen screen</div>
        <div class="card pad stack">
          {#if s.features.kot_enabled && s.features.kitchen_screen}
            <p style="margin:0">On the kitchen tablet: set it up as above, then sign in as a person with the <b>Kitchen</b> role (add one under People & PINs). It only ever sees KOTs — never bills, cash or reports.</p>
          {:else}
            <p style="margin:0" class="muted">Switch on <b>Kitchen tickets (KOT)</b> and <b>Kitchen screen</b> under Bill, tax & discounts to use a kitchen tablet.</p>
          {/if}
        </div>
        {#if app.status?.certificate}
          <div class="section-title">Encryption certificate</div>
          <div class="card pad stack">
            <span>Name: <b>{app.status.certificate.name}</b></span>
            <span class="hint mono" style="word-break:break-all">SHA-256 {app.status.certificate.fingerprint}</span>
            <span class="hint">Made by TableBill on this computer and kept in its encrypted data. It can only vouch for addresses on this Wi-Fi, never for any website.</span>
            <div class="row"><span class="spacer"></span><button class="btn danger" onclick={replaceCertificate}>Replace certificate…</button></div>
          </div>
        {/if}
      {/if}
    {:else if current === 'email'}
      <h2>Email</h2>
      <p class="muted">Send bills as PDF from your own email account.</p>
      <div class="card pad stack">
        <Switch bind:checked={s.email.enabled} label="Send bills by email" />
        {#if s.email.enabled}
          <div class="grid2">
            <label class="lbl"><span>SMTP server</span><input class="field mono" bind:value={s.email.smtp_host} placeholder="smtp.gmail.com" /></label>
            <label class="lbl"><span>Port</span><input class="field" type="number" bind:value={s.email.smtp_port} placeholder="587" /></label>
            <label class="lbl"><span>Username</span><input class="field" bind:value={s.email.username} autocomplete="off" /></label>
            <label class="lbl"><span>Password / app password</span><input class="field" type="password" bind:value={s.email.password} autocomplete="new-password" /></label>
            <label class="lbl"><span>From name</span><input class="field" bind:value={s.email.from_name} placeholder={s.business.name} /></label>
            <label class="lbl"><span>From address</span><input class="field" bind:value={s.email.from_address} placeholder="Same as username" /></label>
          </div>
          <div class="seg"><button class:on={s.email.security === 'start_tls'} onclick={() => (s.email.security = 'start_tls')}>STARTTLS (587)</button><button class:on={s.email.security === 'tls'} onclick={() => (s.email.security = 'tls')}>SSL/TLS (465)</button></div>
          <p class="hint">Gmail: smtp.gmail.com, port 587, and an “app password” (Google Account → Security). Microsoft 365: smtp.office365.com, 587. The password is stored encrypted on this computer.</p>
        {/if}
      </div>
    {:else if current === 'people'}
      {#if isOwner()}
        <h2>People & PINs</h2>
        <p class="muted"><b>Owners</b> can change settings, the menu and cancel bills. <b>Staff</b> take orders, print bills and record payments. <b>Kitchen</b> only sees the kitchen screen.</p>
        <div class="card">
          <div class="list">
            {#each users as u (u.id)}
              <div class="item click" onclick={() => (userEdit = { ...u, pin: '' })} onkeydown={() => {}} role="button" tabindex="0">
                <div class="avatar">{u.name[0]}</div>
                <span class="grow">{u.name}{#if !u.active} <span class="badge">Removed</span>{/if}</span>
                <span class="badge {u.role === 'owner' ? 'busy' : ''}">{u.role === 'owner' ? 'Owner' : u.role === 'kitchen' ? 'Kitchen' : 'Staff'}</span>
              </div>
            {/each}
          </div>
        </div>
        <div class="row" style="margin-top:12px"><span class="spacer"></span><button class="btn primary" onclick={() => (userEdit = { id: null, name: '', role: 'staff', pin: '', active: true })}><Icon name="plus" />Add person</button></div>
      {/if}
      <div class="section-title">Change my PIN</div>
      <div class="card pad">
        <div class="grid3">
          <label class="lbl"><span>Current PIN</span><input class="field" type="password" inputmode="numeric" bind:value={pinChange.old_pin} /></label>
          <label class="lbl"><span>New PIN</span><input class="field" type="password" inputmode="numeric" bind:value={pinChange.new_pin} /></label>
          <div class="row" style="align-items:flex-end"><button class="btn" disabled={pinChange.new_pin.length < 4} onclick={changePin}>Change PIN</button></div>
        </div>
      </div>
    {:else if current === 'appearance'}
      <h2>Appearance</h2>
      <div class="card pad stack">
        <div class="lbl"><span>Look</span>
          <div class="seg">
            {#each [['auto', 'Match this device'], ['windows', 'Windows'], ['macos', 'macOS'], ['linux', 'Linux']] as [v, l]}
              <button class:on={s.appearance.theme === v} onclick={() => ((s.appearance.theme = v), applyAppearance(s.appearance))}>{l}</button>
            {/each}
          </div>
        </div>
        <div class="lbl"><span>Light or dark</span>
          <div class="seg">
            {#each [['auto', 'Automatic'], ['light', 'Light'], ['dark', 'Dark']] as [v, l]}
              <button class:on={s.appearance.mode === v} onclick={() => ((s.appearance.mode = v), applyAppearance(s.appearance))}>{l}</button>
            {/each}
          </div>
        </div>
        <div class="lbl"><span>Text size</span>
          <div class="seg">
            {#each [['normal', 'Normal'], ['large', 'Large']] as [v, l]}
              <button class:on={s.appearance.text_size === v} onclick={() => ((s.appearance.text_size = v), applyAppearance(s.appearance))}>{l}</button>
            {/each}
          </div>
        </div>
        {#if !isOwner()}<p class="hint">Only the owner can save appearance for everyone.</p>{/if}
      </div>
    {:else if current === 'security'}
      <h2>Backup & security</h2>
      {#if app.status?.key_location === 'file'}
        <div class="card pad warnbox">This computer has no secure password store, so the encryption key is kept in a protected file next to the data. Keep your recovery key and backups safe.</div>
      {/if}
      <div class="section-title">Backups</div>
      <div class="card pad stack">
        <Switch bind:checked={s.backup.daily} label="Back up automatically every day" hint="Backups are encrypted and include everything: bills, menu, settings, staff, bookings and day closings." />
        {#if s.backup.daily}
          <div class="grid2">
            <label class="lbl"><span>Back up every day at</span><input class="field" type="time" bind:value={s.backup.time} />
              <span class="hint">Your closing time works well. If TableBill isn't open then, it backs up as soon as it opens next.</span></label>
            <div class="lbl"><span>&nbsp;</span><Switch bind:checked={s.backup.on_day_close} label="Also back up when the day is closed" /></div>
          </div>
        {/if}
        <div class="grid2">
          <div class="lbl"><span>Backups are saved in</span>
            <div class="row" style="gap:6px">
              <input class="field mono small grow" bind:value={s.backup.folder} placeholder={backups?.folder || 'Documents/TableBill/Backups'} readonly={app.local} />
              {#if app.local}<button class="btn" onclick={() => (picking = 'backup')}><Icon name="folder" />Choose folder…</button>{/if}
            </div>
            <span class="hint">{s.backup.folder ? '' : 'Standard place: Documents › TableBill › Backups. '}A OneDrive, Google Drive or iCloud folder keeps a copy safe even if this computer breaks.</span>
          </div>
          <label class="lbl"><span>Keep the last</span><input class="field" type="number" min="3" max="365" bind:value={s.backup.keep} /></label>
        </div>
        {#if app.local && dataFolder}
          <div class="lbl"><span>Live data (bills, menu, settings) is kept in</span>
            <div class="row" style="gap:6px">
              <input class="field mono small grow" value={dataFolder.current} readonly />
              {#if !dataFolder.fixed}<button class="btn" onclick={() => (picking = 'data')}><Icon name="folder" />Move…</button>{/if}
              {#if dataFolder.chosen && !dataFolder.fixed}<button class="btn ghost" onclick={() => (moveTo = '')}>Move back to standard</button>{/if}
            </div>
            <span class="hint">{dataFolder.fixed ? 'Set by the --data-dir option this TableBill was started with.' : dataFolder.chosen ? 'A folder you chose. Keep that drive connected while TableBill runs.' : 'The standard place on this computer. You can move it to another drive, for example D:.'}</span>
          </div>
        {/if}
        <div class="lbl"><span>PDFs, reports and Tally files are saved in</span>
          <div class="row" style="gap:6px">
            <input class="field mono small grow" bind:value={s.export_dir} placeholder="Documents/TableBill" readonly={app.local} />
            {#if app.local}<button class="btn" onclick={() => (picking = 'export')}><Icon name="folder" />Choose folder…</button>{/if}
            {#if s.export_dir}<button class="btn ghost" onclick={() => (s.export_dir = '')}>Use standard</button>{/if}
          </div>
        </div>
        <div class="row wrap">
          <button class="btn" onclick={backupNow} disabled={dirty} title={dirty ? 'Press Save first' : ''}><Icon name="backup" />Back up now</button>
          {#if app.local}<button class="btn" onclick={() => api.post('/system/reveal', { folder: 'backups' })}><Icon name="folder" />Open folder</button>{/if}
        </div>
        {#if backups?.backups?.length}
          <div class="list small">
            {#each backups.backups.slice(0, 10) as b}
              <div class="item"><span class="grow mono">{b.name}</span><span class="muted">{Math.round(b.bytes / 1024)} KB</span>
                {#if app.local}<button class="btn ghost" onclick={() => (restoreName = b.name)}>Restore</button>{/if}</div>
            {/each}
          </div>
        {/if}
      </div>
      {#if app.local}
        <div class="section-title">Recovery key</div>
        <div class="card pad stack">
          <p class="muted">Needed to open backups on another computer. Enter your PIN to see it.</p>
          {#if shownKey}
            <div class="mono keybox">{shownKey}</div>
          {:else}
            <div class="row"><input class="field" style="width:140px" type="password" inputmode="numeric" placeholder="Your PIN" bind:value={keyPin} /><button class="btn" onclick={showKey}>Show recovery key</button></div>
          {/if}
        </div>
      {/if}
      <div class="section-title">Activity log</div>
      <div class="card">
        <div class="list small audit">
          {#each audit as a (a.id)}
            <div class="item"><span class="muted" style="width:130px">{dateTime(a.at)}</span><span style="width:120px">{a.actor}</span><span class="grow"><b>{a.action}</b> {a.detail}</span></div>
          {/each}
        </div>
      </div>
    {:else if current === 'extensions'}
      <h2>Extensions</h2>
      <p class="muted">Connect other tools — payment gateways, WhatsApp senders, accounting — built by developers on TableBill's open API. Each extension only gets the permissions you tick. <a href="https://github.com/neel28sarkar/tablebill/blob/main/docs/EXTENDING.md" target="_blank" rel="noopener">Developer guide</a></p>
      <div class="section-title">Extension keys</div>
      <div class="card">
        <div class="list">
          {#each tokens as t (t.id)}
            <div class="item" class:off={!t.active}>
              <span class="grow"><b>{t.name}</b><br /><span class="small muted">{t.scopes.join(', ')} · last used {t.last_used ? dateTime(t.last_used) : 'never'}</span></span>
              {#if t.active}<button class="btn danger" onclick={async () => { await api.del('/extensions/tokens/' + t.id); loadExt(); }}>Revoke</button>{:else}<span class="badge">Revoked</span>{/if}
            </div>
          {:else}<div class="item muted">None yet</div>{/each}
        </div>
      </div>
      <div class="row" style="margin-top:10px"><span class="spacer"></span><button class="btn" onclick={() => (newToken = { name: '', scopes: [] })}><Icon name="plus" />New extension key</button></div>
      <div class="section-title">Webhooks</div>
      <div class="card">
        <div class="list">
          {#each hooks as h (h.id)}
            <div class="item"><span class="grow"><b>{h.name}</b><br /><span class="small muted mono">{h.url}</span><br /><span class="small muted">{h.events.join(', ')}</span></span>
              <button class="btn danger" onclick={async () => { await api.del('/extensions/webhooks/' + h.id); loadExt(); }}>Remove</button></div>
          {:else}<div class="item muted">None yet</div>{/each}
        </div>
      </div>
      <div class="row" style="margin-top:10px"><span class="spacer"></span><button class="btn" onclick={() => (newHook = { name: '', url: 'https://', events: [] })}><Icon name="plus" />New webhook</button></div>
    {:else if current === 'about'}
      <h2>About TableBill</h2>
      <div class="card pad stack">
        <div class="row"><img src="/icon.svg" alt="" width="48" height="48" /><div><b>TableBill {app.status?.version}</b><br /><span class="muted">Free, open-source billing for restaurants and cafés</span></div></div>
        <p>Licensed under the Apache License 2.0. Your data stays on your computer, encrypted.</p>
        <p class="muted small">Data folder: <span class="mono">{app.status?.data_dir || '—'}</span></p>
        <p><a href="https://github.com/neel28sarkar/tablebill" target="_blank" rel="noopener">github.com/neel28sarkar/tablebill</a></p>
      </div>
    {/if}

    {#if dirty && isOwner() && !['tables', 'people', 'extensions', 'about'].includes(current)}
      <div class="savebar card">
        <span class="grow">You have unsaved changes</span>
        <button class="btn" onclick={revert}>Discard</button>
        <button class="btn primary" disabled={saving} onclick={save}>Save</button>
      </div>
    {:else if current === 'bill' && (gstPct !== bpLabel(app.settings.features.gst_rate_bp) || scPct !== bpLabel(app.settings.features.service_charge_bp))}
      <div class="savebar card"><span class="grow">You have unsaved changes</span><button class="btn primary" disabled={saving} onclick={save}>Save</button></div>
    {/if}
  </section>
</div>

{#if tableEdit}
  <Dialog title={tableEdit.id ? 'Edit table' : 'New table'} onclose={() => (tableEdit = null)}>
    <div class="stack">
      <div class="grid2">
        <label class="lbl"><span>Name</span><input class="field" bind:value={tableEdit.name} maxlength="20" placeholder="T1" /></label>
        <label class="lbl"><span>Chairs</span><input class="field" type="number" min="1" max="100" bind:value={tableEdit.seats} /></label>
      </div>
      <label class="lbl"><span>Area (optional)</span><input class="field" bind:value={tableEdit.section} placeholder="e.g. AC hall" /></label>
      <Switch bind:checked={tableEdit.active} label="Show on the Tables screen" />
    </div>
    {#snippet footer()}
      {#if tableEdit.id}<button class="btn danger" onclick={deleteTable}>Delete</button><span class="spacer"></span>{/if}
      <button class="btn" onclick={() => (tableEdit = null)}>Cancel</button>
      <button class="btn primary" disabled={!tableEdit.name} onclick={saveTable}>Save</button>
    {/snippet}
  </Dialog>
{/if}

{#if picking}
  <FolderPicker
    title={picking === 'backup' ? 'Where should backups be saved?' : picking === 'data' ? 'Where should TableBill keep its live data?' : 'Where should PDFs and reports be saved?'}
    start={picking === 'backup' ? s.backup.folder : picking === 'data' ? '' : s.export_dir}
    onclose={() => (picking = '')}
    onpick={(p) => {
      if (picking === 'data') {
        moveTo = p;
        picking = '';
        return;
      }
      if (picking === 'backup') s.backup.folder = p;
      else s.export_dir = p;
      picking = '';
      toast('Folder chosen. Press Save to keep it.', 'info');
    }}
  />
{/if}

{#if moveTo !== null}
  <Dialog title="Move TableBill's data?" onclose={() => !moving && (moveTo = null)}>
    <div class="stack">
      <p>TableBill will move its live data to:</p>
      <p class="mono" style="word-break:break-all"><b>{moveTo || dataFolder?.standard}</b>{moveTo ? '' : ' (the standard place)'}</p>
      <p class="muted">It makes a backup first, copies everything, checks the copy, then switches over and removes the old copy. Phones and screens pause for a few seconds. Choose an empty folder on a drive that stays connected.</p>
    </div>
    {#snippet footer()}
      <button class="btn" disabled={moving} onclick={() => (moveTo = null)}>Cancel</button>
      <button class="btn primary" disabled={moving} onclick={moveData}>{#if moving}<span class="spinner small"></span>Moving…{:else}Move data{/if}</button>
    {/snippet}
  </Dialog>
{/if}

{#if userEdit}
  <Dialog title={userEdit.id ? 'Edit ' + userEdit.name : 'Add person'} onclose={() => (userEdit = null)}>
    <div class="stack">
      <label class="lbl"><span>Name</span><input class="field" bind:value={userEdit.name} maxlength="40" /></label>
      <div class="lbl"><span>Role</span>
        <div class="seg"><button class:on={userEdit.role === 'staff'} onclick={() => (userEdit.role = 'staff')}>Staff</button><button class:on={userEdit.role === 'kitchen'} onclick={() => (userEdit.role = 'kitchen')}>Kitchen</button><button class:on={userEdit.role === 'owner'} onclick={() => (userEdit.role = 'owner')}>Owner</button></div>
      </div>
      <label class="lbl"><span>{userEdit.id ? 'New PIN (leave empty to keep)' : 'PIN (4–8 digits)'}</span><input class="field" type="password" inputmode="numeric" maxlength="8" bind:value={userEdit.pin} autocomplete="new-password" /></label>
      {#if userEdit.id}<Switch bind:checked={userEdit.active} label="Can sign in" />{/if}
    </div>
    {#snippet footer()}
      <button class="btn" onclick={() => (userEdit = null)}>Cancel</button>
      <button class="btn primary" disabled={!userEdit.name || (!userEdit.id && userEdit.pin.length < 4)} onclick={saveUser}>Save</button>
    {/snippet}
  </Dialog>
{/if}

{#if restoreName}
  <Dialog title="Restore this backup?" onclose={() => (restoreName = null)}>
    <p>All current data is replaced by <span class="mono">{restoreName}</span>. A backup of the current data is made first, so this can be undone.</p>
    {#snippet footer()}
      <button class="btn" onclick={() => (restoreName = null)}>Cancel</button>
      <button class="btn danger solid" onclick={restore}>Restore</button>
    {/snippet}
  </Dialog>
{/if}

{#if newToken && catalog}
  <Dialog title="New extension key" onclose={() => (newToken = null)}>
    <div class="stack">
      <label class="lbl"><span>Extension name</span><input class="field" bind:value={newToken.name} placeholder="e.g. Razorpay payments" /></label>
      <div class="lbl"><span>What may it do?</span>
        {#each catalog.scopes as sc}
          <label class="row" style="cursor:pointer"><input type="checkbox" checked={newToken.scopes.includes(sc.id)} onchange={(e) => {
            const on = (e.target as HTMLInputElement).checked;
            newToken.scopes = on ? [...newToken.scopes, sc.id] : newToken.scopes.filter((x: string) => x !== sc.id);
          }} />{sc.label} <span class="faint mono small">{sc.id}</span></label>
        {/each}
      </div>
    </div>
    {#snippet footer()}
      <button class="btn" onclick={() => (newToken = null)}>Cancel</button>
      <button class="btn primary" disabled={!newToken.name || !newToken.scopes.length} onclick={createToken}>Create key</button>
    {/snippet}
  </Dialog>
{/if}

{#if newHook && catalog}
  <Dialog title="New webhook" onclose={() => (newHook = null)}>
    <div class="stack">
      <label class="lbl"><span>Name</span><input class="field" bind:value={newHook.name} placeholder="e.g. WhatsApp sender" /></label>
      <label class="lbl"><span>Address (https://…)</span><input class="field mono" bind:value={newHook.url} /></label>
      <div class="lbl"><span>Send these events</span>
        {#each catalog.events as ev}
          <label class="row" style="cursor:pointer"><input type="checkbox" checked={newHook.events.includes(ev.id)} onchange={(e) => {
            const on = (e.target as HTMLInputElement).checked;
            newHook.events = on ? [...newHook.events, ev.id] : newHook.events.filter((x: string) => x !== ev.id);
          }} />{ev.label} <span class="faint mono small">{ev.id}</span></label>
        {/each}
      </div>
    </div>
    {#snippet footer()}
      <button class="btn" onclick={() => (newHook = null)}>Cancel</button>
      <button class="btn primary" disabled={!newHook.name || !newHook.events.length} onclick={createHook}>Create</button>
    {/snippet}
  </Dialog>
{/if}

{#if secret}
  <Dialog title={secret.title} onclose={() => (secret = null)}>
    <p>Copy it now and give it to the extension. <b>It will not be shown again.</b></p>
    <div class="mono keybox">{secret.value}</div>
    {#snippet footer()}
      <button class="btn" onclick={() => navigator.clipboard?.writeText(secret!.value)}><Icon name="copy" />Copy</button>
      <button class="btn primary" onclick={() => (secret = null)}>Done</button>
    {/snippet}
  </Dialog>
{/if}

<style>
  .layout {
    display: flex;
    height: 100%;
    min-height: 0;
  }
  .tabs {
    width: 236px;
    flex: none;
    padding: 24px 8px;
    border-right: 1px solid var(--border);
    overflow: auto;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .tab {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 8px 12px;
    border: none;
    background: none;
    border-radius: var(--r-md);
    text-align: left;
    cursor: pointer;
  }
  .tab:hover {
    background: var(--surface-hover);
  }
  .tab.on {
    background: var(--nav-active);
    font-weight: 600;
  }
  .main {
    flex: 1;
    min-width: 0;
    overflow: auto;
    padding: 24px 32px 100px;
    max-width: 860px;
  }
  .main > h2 {
    margin-bottom: 4px;
  }
  .main > .card {
    margin-top: 12px;
  }
  .phone-tabs {
    display: none;
    margin-bottom: 12px;
  }
  .savebar {
    position: sticky;
    bottom: 16px;
    display: flex;
    gap: 8px;
    align-items: center;
    padding: 10px 14px;
    margin-top: 20px;
    box-shadow: var(--shadow-pop);
    animation: slide-in 0.15s;
  }
  .avatar {
    width: 30px;
    height: 30px;
    border-radius: 50%;
    background: var(--accent);
    color: var(--accent-text);
    display: grid;
    place-items: center;
    font-weight: 600;
  }
  .qrprev {
    width: 120px;
    background: #fff;
    padding: 6px;
    border-radius: var(--r-md);
    box-shadow: var(--shadow-card);
    flex: none;
  }
  .qrprev.big {
    width: 180px;
  }
  .qrprev :global(svg) {
    width: 100%;
    height: auto;
    display: block;
  }
  .keybox {
    padding: 12px;
    background: var(--surface-2);
    border-radius: var(--r-md);
    word-break: break-all;
    user-select: all;
  }
  .warnbox {
    background: var(--warn-bg);
    color: var(--warn);
    margin-top: 12px;
  }
  .audit {
    max-height: 360px;
    overflow: auto;
  }
  .off {
    opacity: 0.55;
  }
  tr.off td {
    opacity: 0.55;
  }
  a {
    color: var(--accent);
  }
  @media (max-width: 760px) {
    .tabs {
      display: none;
    }
    .phone-tabs {
      display: block;
    }
    .main {
      padding: 16px 12px 100px;
    }
  }
  .steps {
    margin: 0;
    padding-left: 20px;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
</style>
