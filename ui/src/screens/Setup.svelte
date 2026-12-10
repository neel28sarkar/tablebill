<script lang="ts">
  import { api, setToken } from '../lib/api';
  import { fail } from '../lib/app.svelte';
  import { readQrFromFile } from '../lib/qr';
  import { toBp } from '../lib/format';
  import { printReceipt } from '../lib/print';
  import Icon from '../components/Icon.svelte';
  import Switch from '../components/Switch.svelte';
  import FolderPicker from '../components/FolderPicker.svelte';
  import { app } from '../lib/app.svelte';

  let { ondone }: { ondone: (token: string) => void } = $props();

  let step = $state(1);
  let busy = $state(false);
  // step 1
  let business = $state('');
  let owner = $state('');
  let pin = $state('');
  let pin2 = $state('');
  // step 2
  let token = '';
  let recoveryKey = $state('');
  let saved = $state(false);
  // step 3
  // How many tables of each size (chairs per table).
  let sizes = $state<{ seats: number; count: number }[]>([
    { seats: 2, count: 2 },
    { seats: 4, count: 6 },
    { seats: 6, count: 2 },
    { seats: 8, count: 0 },
  ]);
  const totalTables = $derived(sizes.reduce((n, x) => n + (Number(x.count) || 0), 0));
  // How the place serves: tables and takeaway, takeaway only (no tables), or tables only.
  let serve = $state<'both' | 'takeaway' | 'tables'>('both');
  let paper = $state(80);
  let vpa = $state('');
  let gst = $state(false);
  let gstRate = $state('5');
  let gstin = $state('');
  let qrMsg = $state('');
  // Where the data and the daily backups go (empty = the standard places).
  let dataFolder = $state('');
  let backupFolder = $state('');
  let backupTime = $state('23:00');
  let picking = $state<'' | 'data' | 'backup'>('');
  let movingData = $state(false);

  const pinOk = $derived(/^\d{4,8}$/.test(pin) && pin === pin2);

  async function create() {
    busy = true;
    try {
      const r = await api.post('/setup', { business_name: business, owner_name: owner, pin });
      token = r.token;
      setToken(token);
      recoveryKey = r.recovery_key;
      step = 2;
    } catch (e) {
      fail(e);
    } finally {
      busy = false;
    }
  }

  function printKey() {
    printReceipt({
      columns: paper === 58 ? 32 : 48,
      paper_width_mm: paper,
      blocks: [
        { kind: 'text', text: 'TableBill recovery key', align: 'center', bold: true, big: false },
        { kind: 'text', text: business, align: 'center', bold: false, big: false },
        { kind: 'rule', ch: '-' },
        ...recoveryKey.split('-').reduce((rows: any[], part, i, all) => {
          if (i % 2 === 0) rows.push({ kind: 'text', text: all.slice(i, i + 2).join('-'), align: 'center', bold: true, big: false });
          return rows;
        }, []),
        { kind: 'rule', ch: '-' },
        { kind: 'text', text: 'Keep this safe. It is needed to open your backups on a new computer.', align: 'left', bold: false, big: false },
      ],
    });
  }

  async function scanQr(e: Event) {
    const f = (e.target as HTMLInputElement).files?.[0];
    if (!f) return;
    qrMsg = 'Reading…';
    const text = await readQrFromFile(f);
    if (!text) return (qrMsg = 'No QR code found in that picture. Try a clearer photo or type the UPI ID.');
    try {
      const r = await api.post('/upi/parse', { text });
      vpa = r.vpa;
      qrMsg = `Found ${r.vpa}`;
    } catch (err: any) {
      qrMsg = err.message;
    }
  }

  async function finish() {
    busy = true;
    try {
      const s = await api.get('/settings');
      s.printing.paper_width_mm = paper;
      s.upi.vpa = vpa.trim();
      s.features.gst_enabled = gst;
      s.features.gst_rate_bp = toBp(gstRate) ?? 500;
      s.business.gstin = gstin.trim();
      s.business.country = 'India';
      s.features.dine_in_enabled = serve !== 'takeaway';
      s.features.takeaway_enabled = serve !== 'tables';
      s.backup.daily = true;
      s.backup.time = backupTime || '23:00';
      if (backupFolder) s.backup.folder = backupFolder;
      await api.put('/settings', s);
      if (dataFolder) {
        movingData = true;
        await api.post('/system/data-folder', { folder: dataFolder });
        movingData = false;
      }
      if (serve !== 'takeaway') {
        for (const x of sizes) {
          const n = Math.min(200, Math.max(0, Math.floor(Number(x.count) || 0)));
          if (n > 0) await api.post('/tables/bulk', { count: n, seats: x.seats, prefix: 'T' });
        }
      }
      ondone(token);
    } catch (e) {
      fail(e);
    } finally {
      busy = false;
      movingData = false;
    }
  }
</script>

<div class="wrap">
  <div class="card panel">
    <div class="head">
      <img src="/icon.svg" alt="" width="44" height="44" />
      <div>
        <h1>Welcome to TableBill</h1>
        <p class="muted">Free billing for restaurants and cafés · Step {step} of 3</p>
      </div>
    </div>
    <div class="steps"><span class:on={step >= 1}></span><span class:on={step >= 2}></span><span class:on={step >= 3}></span></div>

    {#if step === 1}
      <form class="stack" onsubmit={(e) => { e.preventDefault(); if (pinOk) create(); }}>
        <label class="lbl"><span>Restaurant or café name</span><input class="field" bind:value={business} placeholder="e.g. Chai Point" required maxlength="80" /></label>
        <label class="lbl"><span>Your name</span><input class="field" bind:value={owner} placeholder="Owner / manager" required maxlength="40" /></label>
        <div class="grid2">
          <label class="lbl"><span>Choose a PIN (4–8 digits)</span><input class="field" type="password" inputmode="numeric" autocomplete="new-password" bind:value={pin} maxlength="8" /></label>
          <label class="lbl"><span>Type the PIN again</span><input class="field" type="password" inputmode="numeric" autocomplete="new-password" bind:value={pin2} maxlength="8" /></label>
        </div>
        <p class="hint">You'll use this PIN to open TableBill. Staff get their own PINs later.</p>
        {#if pin2 && pin !== pin2}<p class="small" style="color:var(--danger)">The PINs don't match.</p>{/if}
        <div class="row"><span class="spacer"></span><button class="btn primary big" disabled={!business || !owner || !pinOk || busy}>Continue</button></div>
      </form>
    {:else if step === 2}
      <div class="stack">
        <h2>Your recovery key</h2>
        <p>Your data is <b>encrypted</b> on this computer. If you move to a new computer or need to open a backup, you will need this key. <b>Nobody — not even TableBill's makers — can recover it for you.</b></p>
        <div class="key mono">{recoveryKey}</div>
        <div class="row wrap">
          <button class="btn" onclick={() => navigator.clipboard?.writeText(recoveryKey)}><Icon name="copy" />Copy</button>
          <button class="btn" onclick={printKey}><Icon name="print" />Print</button>
        </div>
        <label class="row" style="cursor:pointer"><input type="checkbox" bind:checked={saved} /> I've written it down or printed it and kept it safe</label>
        <div class="row"><span class="spacer"></span><button class="btn primary big" disabled={!saved} onclick={() => (step = 3)}>Continue</button></div>
      </div>
    {:else}
      <div class="stack">
        <h2>Quick setup</h2>
        <p class="muted">You can change all of this later in Settings.</p>
        <div class="lbl">
          <span>How do you serve?</span>
          <div class="seg">
            <button class:on={serve === 'both'} onclick={() => (serve = 'both')}>Tables and takeaway</button>
            <button class:on={serve === 'takeaway'} onclick={() => (serve = 'takeaway')}>Takeaway only</button>
            <button class:on={serve === 'tables'} onclick={() => (serve = 'tables')}>Tables only</button>
          </div>
          {#if serve === 'takeaway'}<span class="hint">No tables or chairs: each order gets a token number for the day (Takeaway #12).</span>{/if}
        </div>
        {#if serve !== 'takeaway'}
        <div class="lbl">
          <span>Your tables <span class="faint">· {totalTables} in all</span></span>
          <div class="sizes">
            {#each sizes as x}
              <label class="size">
                <span class="chairs">{x.seats} chairs</span>
                <input class="field num" type="number" min="0" max="200" bind:value={x.count} aria-label={`Tables with ${x.seats} chairs`} />
              </label>
            {/each}
          </div>
          <span class="hint">How many tables of each size. Other sizes, names and areas (AC hall, Terrace) can be set later in Settings → Tables.</span>
        </div>
        {/if}
        <div class="lbl">
          <span>Thermal paper width</span>
          <div class="seg">
            <button class:on={paper === 58} onclick={() => (paper = 58)}>58 mm (2 inch)</button>
            <button class:on={paper === 80} onclick={() => (paper = 80)}>80 mm (3 inch)</button>
          </div>
        </div>
        <label class="lbl">
          <span>UPI ID for payments</span>
          <div class="row">
            <input class="field grow" bind:value={vpa} placeholder="name@bank" />
            <label class="btn"><Icon name="upi" />Scan your QR<input type="file" accept="image/*" class="hidden" onchange={scanQr} /></label>
          </div>
          <span class="hint">{qrMsg || 'Upload a photo or screenshot of your shop UPI QR and TableBill reads the ID from it.'}</span>
        </label>
        <Switch bind:checked={gst} label="Charge GST on bills" hint="Only if you are GST-registered. Not registered? Leave this off — TableBill works fully without a GSTIN." />
        {#if gst}
          <div class="grid2">
            <label class="lbl"><span>GST rate (%)</span><input class="field" bind:value={gstRate} inputmode="decimal" /></label>
            <label class="lbl"><span>GSTIN (needed to charge GST)</span><input class="field mono" bind:value={gstin} maxlength="15" placeholder="15 characters" /></label>
          </div>
        {/if}
        <div class="lbl">
          <span>Your data and daily backups</span>
          <div class="card pad stack folders">
            <div class="folder">
              <div class="grow"><b>Live data</b> (bills, menu, settings)<br /><span class="mono small muted">{dataFolder || app.status?.data_dir || 'Standard place on this computer'}</span></div>
              <button class="btn" onclick={() => (picking = 'data')}><Icon name="folder" />Change…</button>
              {#if dataFolder}<button class="btn ghost" onclick={() => (dataFolder = '')}>Standard</button>{/if}
            </div>
            <div class="folder">
              <div class="grow"><b>Daily backups</b> (encrypted)<br /><span class="mono small muted">{backupFolder || 'Documents › TableBill › Backups'}</span></div>
              <button class="btn" onclick={() => (picking = 'backup')}><Icon name="folder" />Change…</button>
              {#if backupFolder}<button class="btn ghost" onclick={() => (backupFolder = '')}>Standard</button>{/if}
            </div>
            <label class="folder">
              <div class="grow"><b>Back up every day at</b><br /><span class="small muted">Your closing time works well.</span></div>
              <input class="field" type="time" bind:value={backupTime} style="width:auto" />
            </label>
          </div>
          <span class="hint">The standard places are fine for most. A backup folder in OneDrive or Google Drive, or on a pen drive, keeps a copy safe if this computer breaks. You can change all of this later in Settings → Backup &amp; security.</span>
        </div>
        <div class="row"><span class="spacer"></span><button class="btn primary big" disabled={busy || (gst && gstin.trim().length !== 15)} onclick={finish}>{#if movingData}<span class="spinner small"></span>Moving data…{:else}Start using TableBill{/if}</button></div>
      </div>
    {/if}
  </div>
</div>

{#if picking}
  <FolderPicker
    title={picking === 'data' ? 'Where should TableBill keep its live data?' : 'Where should the daily backups be saved?'}
    start={picking === 'data' ? dataFolder : backupFolder}
    onclose={() => (picking = '')}
    onpick={(p) => {
      if (picking === 'data') dataFolder = p;
      else backupFolder = p;
      picking = '';
    }}
  />
{/if}

<style>
  .folders {
    gap: 10px;
  }
  .folder {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
  }
  .wrap {
    min-height: 100%;
    display: grid;
    place-items: center;
    padding: 24px;
  }
  .panel {
    width: min(620px, 100%);
    padding: 28px 32px;
  }
  .head {
    display: flex;
    gap: 16px;
    align-items: center;
    margin-bottom: 18px;
  }
  .steps {
    display: flex;
    gap: 6px;
    margin-bottom: 22px;
  }
  .steps span {
    flex: 1;
    height: 4px;
    border-radius: 4px;
    background: var(--border-strong);
    transition: background 0.3s;
  }
  .steps span.on {
    background: var(--accent);
  }
  .key {
    font-size: 1.15em;
    padding: 16px;
    border-radius: var(--r-lg);
    background: var(--surface-2);
    border: 1px dashed var(--border-strong);
    word-break: break-all;
    letter-spacing: 0.04em;
    text-align: center;
    user-select: all;
  }
  .sizes {
    display: grid;
    grid-template-columns: repeat(4, 1fr);
    gap: 8px;
  }
  .size {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .size .chairs {
    font-size: 13px;
    color: var(--text-2);
  }
  @media (max-width: 480px) {
    .sizes {
      grid-template-columns: repeat(2, 1fr);
    }
  }
</style>
