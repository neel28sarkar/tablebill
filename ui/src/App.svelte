<script lang="ts">
  import { onMount } from 'svelte';
  import { api, hasToken, setToken, subscribe, whenSignedOut, whenDeviceNotApproved, enterPractice, leavePractice } from './lib/api';
  import { app, toasts, go, loadSettings, isOwner, fail, toast } from './lib/app.svelte';
  import { applyAppearance } from './lib/theme';
  import Icon from './components/Icon.svelte';
  import Setup from './screens/Setup.svelte';
  import Login from './screens/Login.svelte';
  import Recover from './screens/Recover.svelte';
  import DataMissing from './screens/DataMissing.svelte';
  import Floor from './screens/Floor.svelte';
  import Order from './screens/Order.svelte';
  import Bills from './screens/Bills.svelte';
  import Reports from './screens/Reports.svelte';
  import MenuAdmin from './screens/MenuAdmin.svelte';
  import Settings from './screens/Settings.svelte';
  import Help from './screens/Help.svelte';
  import Pair from './screens/Pair.svelte';
  import Kitchen from './screens/Kitchen.svelte';
  import DayClose from './screens/DayClose.svelte';
  import Bookings from './screens/Bookings.svelte';
  import Dialog from './components/Dialog.svelte';
  import PrintPreview from './components/PrintPreview.svelte';
  import Tour from './components/Tour.svelte';
  import HelpPanel from './components/HelpPanel.svelte';
  import Spotlight from './components/Spotlight.svelte';
  import { OWNER_TOUR, STAFF_TOUR } from './help/content';

  let phase = $state<'loading' | 'locked' | 'missing' | 'moving' | 'setup' | 'login' | 'ready' | 'offline' | 'pair' | 'kitchen'>('loading');
  let kitchenName = $state('');
  let unsub: (() => void) | null = null;
  // Screens re-fetch when this changes.
  let tick = $state(0);

  async function boot() {
    try {
      app.status = await api.get('/status');
    } catch {
      phase = 'offline';
      setTimeout(boot, 3000);
      return;
    }
    // The data is being moved to another folder: wait a moment.
    if (app.status.moving) {
      phase = 'moving';
      setTimeout(boot, 1000);
      return;
    }
    // Phones and tablets: the owner must approve this device first.
    if (!app.status.local && app.status.device !== 'approved') return (phase = 'pair');
    if (app.status.data_missing) return (phase = 'missing');
    if (app.status.locked) return (phase = 'locked');
    if (!app.status.setup) return (phase = app.status.local ? 'setup' : 'login');
    if (!hasToken()) return (phase = 'login');
    try {
      const me = await api.get('/me');
      app.me = me.user;
      app.local = me.local;
      if (me.user.role === 'kitchen') {
        // Kitchen sign-in: only the kitchen screen, nothing else.
        const k = await api.get('/kitchen/info');
        kitchenName = k.business_name;
        applyAppearance(k.appearance);
        phase = 'kitchen';
        startLive();
        return;
      }
      await loadSettings();
      phase = 'ready';
      startLive();
      maybeFirstTour();
    } catch {
      phase = 'login';
    }
  }

  function startLive() {
    unsub?.();
    unsub = subscribe((e) => {
      if (e.event === 'connected') app.online = true;
      else if (e.event === 'disconnected') app.online = false;
      else if (e.event === 'settings.updated' && phase === 'ready') loadSettings().catch(() => {});
      else if (e.event === 'device.requested' && app.local && isOwner()) asking = e.data;
      else if (e.event === 'device.requested' && app.local) toast('A phone is waiting for approval. The owner can approve it in Settings → Waiter phones & kitchen.', 'info', 8000);
      else if (e.event === 'kot.ready' && app.me?.role !== 'kitchen') {
        toast(`${e.data?.place ?? 'An order'} is ready${e.data?.kot_no > 1 ? ' (KOT ' + e.data.kot_no + ')' : ''}`, 'ok', 9000);
        try {
          navigator.vibrate?.([200, 80, 200]);
        } catch {}
      }
      tick++;
      window.dispatchEvent(new CustomEvent('tablebill', { detail: e }));
    });
  }

  export async function signedIn(token: string) {
    setToken(token);
    await boot();
  }

  async function lock() {
    try {
      await api.post('/logout');
    } catch {}
    setToken('');
    unsub?.();
    app.me = null;
    phase = 'login';
  }

  // ---------- help, tours, practice ----------
  let tour = $state(false);
  let helpOpen = $state(false);
  let spot = $state<string | null>(null);
  const tourKey = () => `tablebill.tour.${app.status?.business_name}.${app.me?.id}`;
  function maybeFirstTour() {
    if (app.settings?.practice) return;
    try {
      if (!localStorage.getItem(tourKey())) setTimeout(() => (tour = true), 600);
    } catch {}
  }
  function endTour() {
    tour = false;
    try {
      localStorage.setItem(tourKey(), '1');
    } catch {}
  }
  async function startPractice() {
    try {
      const r = await api.post('/practice/start');
      enterPractice(r.token);
      go('/');
      await boot();
    } catch (e) {
      fail(e);
    }
  }
  async function exitPractice() {
    leavePractice();
    go('/');
    await boot();
  }
  async function resetPractice() {
    if (!confirm('Start practice again with a fresh sample restaurant?')) return;
    try {
      await api.post('/practice/reset');
      leavePractice();
      await startPractice();
    } catch (e) {
      fail(e);
    }
  }
  const helpScreen = $derived(app.route.name === 'order' ? 'order' : app.route.name);

  // ---------- approving phones at the counter ----------
  let asking = $state<{ id: number; name: string; code: string } | null>(null);
  async function decide(approve: boolean) {
    if (!asking) return;
    const d = asking;
    asking = null;
    try {
      await api.post(`/devices/${d.id}/${approve ? 'approve' : 'remove'}`);
      toast(approve ? `${d.name} can now use TableBill` : `${d.name} was refused`, approve ? 'ok' : 'info');
    } catch (e) {
      fail(e);
    }
  }
  whenDeviceNotApproved(() => {
    unsub?.();
    app.me = null;
    phase = 'pair';
  });

  whenSignedOut(() => {
    if (phase === 'ready' || phase === 'kitchen') {
      unsub?.();
      app.me = null;
      phase = 'login';
    }
  });

  onMount(() => {
    applyAppearance();
    boot();
  });

  const nav = $derived(
    [
      { id: 'floor', label: app.settings?.features?.dine_in_enabled === false ? 'Orders' : 'Tables', icon: 'tables', path: '/' },
      app.settings?.features?.kot_enabled && app.settings?.features?.kitchen_screen ? { id: 'kitchen', label: 'Kitchen', icon: 'kitchen', path: '/kitchen' } : null,
      { id: 'bills', label: 'Bills', icon: 'bills', path: '/bills' },
      app.settings?.features?.reservations ? { id: 'bookings', label: 'Bookings', icon: 'calendar', path: '/bookings' } : null,
      app.settings?.features?.reports_enabled ? { id: 'reports', label: 'Reports', icon: 'reports', path: '/reports' } : null,
      { id: 'day', label: 'Close day', icon: 'closeday', path: '/day' },
      isOwner() ? { id: 'menu', label: 'Menu', icon: 'menu', path: '/menu' } : null,
      { id: 'settings', label: 'Settings', icon: 'settings', path: '/settings' },
      { id: 'help', label: 'Help', icon: 'info', path: '/help' },
    ].filter(Boolean) as { id: string; label: string; icon: string; path: string }[],
  );
  const active = $derived(app.route.name === 'order' ? 'floor' : app.route.name);
</script>

{#if phase === 'loading'}
  <div class="center-screen"><div class="spinner"></div></div>
{:else if phase === 'offline'}
  <div class="center-screen stack" style="align-items:center">
    <div class="spinner"></div>
    <p class="muted">Connecting to TableBill…</p>
  </div>
{:else if phase === 'moving'}
  <div class="center-screen stack" style="align-items:center">
    <div class="spinner"></div>
    <p class="muted">Moving TableBill's data to the new folder… one moment.</p>
  </div>
{:else if phase === 'missing'}
  <DataMissing onfound={boot} />
{:else if phase === 'locked'}
  <Recover onunlocked={boot} />
{:else if phase === 'setup'}
  <Setup ondone={signedIn} />
{:else if phase === 'login'}
  <Login onsignedin={signedIn} />
{:else if phase === 'pair'}
  <Pair onapproved={boot} />
{:else if phase === 'kitchen'}
  <Kitchen business={kitchenName} onsignout={lock} />
{:else}
  <div class="shell">
    <aside class="sidebar">
      <div class="brand">
        <img src="/icon.svg" alt="" width="26" height="26" />
        <div class="grow">
          <div class="bname">{app.settings?.business?.name || 'TableBill'}</div>
          <div class="faint small">TableBill</div>
        </div>
      </div>
      <nav data-tour="nav">
        {#each nav as n (n.id)}
          <button class="nav" class:on={active === n.id} onclick={() => go(n.path)}>
            <Icon name={n.icon} size={19} /><span>{n.label}</span>
          </button>
        {/each}
      </nav>
      <div class="spacer"></div>
      {#if app.settings?.practice}
        <button class="nav practice-on" onclick={exitPractice} title="Go back to your real restaurant"><Icon name="back" size={19} /><span>Leave practice</span></button>
      {:else}
        <button class="nav" data-tour="practice" onclick={startPractice} title="A pretend restaurant for training. Nothing there is real."><Icon name="refresh" size={19} /><span>Practice mode</span></button>
      {/if}
      {#if !app.online}
        <div class="badge warn" style="margin:0 12px 8px">Reconnecting…</div>
      {/if}
      <div class="who">
        <div class="avatar">{app.me?.name?.[0] ?? '?'}</div>
        <div class="grow">
          <div class="small">{app.me?.name}</div>
          <div class="faint small">{app.me?.role === 'owner' ? 'Owner' : app.me?.role === 'kitchen' ? 'Kitchen' : 'Staff'}</div>
        </div>
        <button class="btn ghost icon" title="Lock (sign out)" onclick={lock}><Icon name="lock" /></button>
      </div>
    </aside>
    <main class="content">
      {#if app.settings?.practice}
        <div class="practice-bar">
          <b>PRACTICE MODE</b><span class="grow">Nothing here is real — bills print “PRACTICE – NOT A BILL” and aren't counted anywhere.</span>
          <button class="btn" onclick={resetPractice}>Start again</button>
          <button class="btn primary" onclick={exitPractice}>Leave practice</button>
        </div>
      {/if}
      {#key app.route.name + (app.route.id ?? '')}
        <div class="page">
          {#if app.route.name === 'order' && app.route.id}
            <Order tableId={app.route.id} {tick} />
          {:else if app.route.name === 'bills'}
            <Bills {tick} openId={app.route.id} />
          {:else if app.route.name === 'reports'}
            <Reports {tick} />
          {:else if app.route.name === 'menu'}
            <MenuAdmin />
          {:else if app.route.name === 'settings'}
            <Settings tab={app.route.tab || 'restaurant'} />
          {:else if app.route.name === 'day'}
            <DayClose {tick} />
          {:else if app.route.name === 'bookings'}
            <Bookings {tick} />
          {:else if app.route.name === 'kitchen'}
            <Kitchen business={app.settings?.business?.name} />
          {:else if app.route.name === 'help'}
            <Help onTour={() => (tour = true)} onPractice={startPractice} />
          {:else}
            <Floor {tick} />
          {/if}
        </div>
      {/key}
    </main>
    <nav class="tabbar">
      {#each nav as n (n.id)}
        <button class:on={active === n.id} onclick={() => go(n.path)}>
          <Icon name={n.icon} size={22} /><span>{n.label}</span>
        </button>
      {/each}
      <button onclick={lock}><Icon name="lock" size={22} /><span>Lock</span></button>
    </nav>
    <button class="help-fab" data-tour="help-button" title="Help for this screen" aria-label="Help" onclick={() => (helpOpen = true)}>?</button>
  </div>
  {#if helpOpen}
    <HelpPanel
      screen={helpScreen}
      onclose={() => (helpOpen = false)}
      onshow={(t) => { helpOpen = false; spot = t; }}
      ontour={() => { helpOpen = false; tour = true; }}
    />
  {/if}
  {#if spot}<Spotlight target={spot} ondone={() => (spot = null)} />{/if}
  {#if tour}<Tour steps={isOwner() ? OWNER_TOUR : STAFF_TOUR} onclose={endTour} />{/if}
{/if}

<PrintPreview />

{#if asking}
  <div class="on-top">
  <Dialog title="Approve this phone?" onclose={() => (asking = null)}>
    <div class="stack">
      <p><b>{asking.name}</b> wants to use TableBill on this Wi-Fi.</p>
      <p>Check the phone shows this code:</p>
      <div class="approve-code">{asking.code}</div>
      <p class="hint">Only approve phones you recognise. You can remove a phone any time in Settings → Waiter phones &amp; kitchen.</p>
    </div>
    {#snippet footer()}
      <button class="btn" onclick={() => decide(false)}>Refuse</button>
      <button class="btn primary" onclick={() => decide(true)}>Approve</button>
    {/snippet}
  </Dialog>
  </div>
{/if}

<div class="toasts" aria-live="polite">
  {#each toasts as t (t.id)}
    <div class="toast {t.kind}">
      {#if t.kind === 'ok'}<span style="color:var(--ok)"><Icon name="check" /></span>{/if}
      <span>{t.text}</span>
    </div>
  {/each}
</div>

<style>
  /* A phone asking for approval comes before any tour or help panel. */
  .on-top :global(.overlay) {
    z-index: 95;
  }
  .approve-code {
    font: 700 40px/1.1 ui-monospace, Menlo, Consolas, monospace;
    letter-spacing: 8px;
    text-align: center;
    padding: 12px 0;
  }
  .center-screen {
    height: 100%;
    display: flex;
    align-items: center;
    justify-content: center;
  }
  .shell {
    display: flex;
    height: 100%;
  }
  .sidebar {
    width: 232px;
    flex: none;
    display: flex;
    flex-direction: column;
    background: var(--bg-sidebar);
    padding: 10px 6px;
    gap: 2px;
  }
  :global(html[data-os='mac']) .sidebar {
    backdrop-filter: blur(30px) saturate(180%);
    -webkit-backdrop-filter: blur(30px) saturate(180%);
    border-right: 1px solid var(--border);
    padding-top: 14px;
  }
  :global(html[data-os='linux']) .sidebar {
    border-right: 1px solid var(--border);
  }
  .brand {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 8px 12px 16px;
  }
  .bname {
    font-weight: 600;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  nav {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .nav {
    position: relative;
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 0 12px;
    min-height: 38px;
    border: none;
    background: transparent;
    border-radius: var(--r-md);
    cursor: pointer;
    text-align: left;
    color: var(--text);
    transition: background 0.1s;
  }
  .nav:hover {
    background: var(--surface-hover);
  }
  .nav.on {
    background: var(--nav-active);
    font-weight: 600;
  }
  :global(html[data-os='windows']) .nav.on::before {
    content: '';
    position: absolute;
    left: 0;
    top: 50%;
    height: 16px;
    margin-top: -8px;
    width: var(--nav-indicator);
    border-radius: 3px;
    background: var(--accent);
  }
  :global(html[data-os='mac']) .nav {
    min-height: 30px;
    padding: 0 10px;
  }
  :global(html[data-os='mac']) .nav.on {
    color: var(--text);
  }
  :global(html[data-os='mac']) .nav :global(svg) {
    color: var(--accent);
  }
  .who {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 10px 8px 4px 12px;
    border-top: 1px solid var(--border);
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
  .content {
    flex: 1;
    min-width: 0;
    overflow: auto;
    background: var(--bg);
  }
  :global(html[data-os='windows']) .content {
    background: var(--surface-2);
    border-top-left-radius: 8px;
    border-left: 1px solid var(--border);
    border-top: 1px solid var(--border);
    margin-top: 0;
  }
  .page {
    height: 100%;
    animation: slide-in 0.18s ease-out;
  }
  .tabbar {
    display: none;
  }
  .help-fab {
    position: fixed;
    right: 18px;
    bottom: 18px;
    width: 40px;
    height: 40px;
    border-radius: 50%;
    border: 1px solid var(--border);
    background: var(--surface);
    color: var(--accent);
    font-weight: 700;
    font-size: 18px;
    box-shadow: var(--shadow-pop);
    cursor: pointer;
    z-index: 20;
    transition: transform 0.1s;
  }
  .help-fab:hover {
    transform: scale(1.06);
  }
  .practice-bar {
    position: sticky;
    top: 0;
    z-index: 15;
    display: flex;
    gap: 10px;
    align-items: center;
    flex-wrap: wrap;
    padding: 8px 16px;
    background: repeating-linear-gradient(-45deg, #f59f00, #f59f00 14px, #f08c00 14px, #f08c00 28px);
    color: #1b1b1b;
  }
  .practice-bar .btn:not(.primary) {
    background: rgba(255, 255, 255, 0.8);
    color: #1b1b1b;
  }
  .practice-on {
    background: #f59f00 !important;
    color: #1b1b1b !important;
  }
  @media (max-width: 760px) {
    .shell {
      flex-direction: column;
    }
    .sidebar {
      display: none;
    }
    .content {
      border-radius: 0 !important;
      border: none !important;
    }
    .tabbar {
      display: flex;
      flex-direction: row;
      justify-content: space-around;
      background: var(--bg-sidebar);
      border-top: 1px solid var(--border);
      padding: 4px 4px max(4px, env(safe-area-inset-bottom));
    }
    .tabbar button {
      flex: 1;
      display: flex;
      flex-direction: column;
      align-items: center;
      gap: 2px;
      padding: 6px 0;
      font-size: 11px;
      border: none;
      background: none;
      color: var(--text-2);
      cursor: pointer;
    }
    .tabbar button.on {
      color: var(--accent);
    }
    .help-fab {
      bottom: calc(74px + env(safe-area-inset-bottom));
      right: 12px;
    }
  }
</style>
