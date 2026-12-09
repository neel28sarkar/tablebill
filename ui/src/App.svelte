<script lang="ts">
  import { onMount } from 'svelte';
  import { api, hasToken, setToken, subscribe, whenSignedOut } from './lib/api';
  import { app, toasts, go, loadSettings, isOwner, fail } from './lib/app.svelte';
  import { applyAppearance } from './lib/theme';
  import Icon from './components/Icon.svelte';
  import Setup from './screens/Setup.svelte';
  import Login from './screens/Login.svelte';
  import Recover from './screens/Recover.svelte';
  import Floor from './screens/Floor.svelte';
  import Order from './screens/Order.svelte';
  import Bills from './screens/Bills.svelte';
  import Reports from './screens/Reports.svelte';
  import MenuAdmin from './screens/MenuAdmin.svelte';
  import Settings from './screens/Settings.svelte';

  let phase = $state<'loading' | 'locked' | 'setup' | 'login' | 'ready' | 'offline'>('loading');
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
    if (app.status.locked) return (phase = 'locked');
    if (!app.status.setup) return (phase = app.status.local ? 'setup' : 'login');
    if (!hasToken()) return (phase = 'login');
    try {
      const me = await api.get('/me');
      app.me = me.user;
      app.local = me.local;
      await loadSettings();
      phase = 'ready';
      startLive();
    } catch {
      phase = 'login';
    }
  }

  function startLive() {
    unsub?.();
    unsub = subscribe((e) => {
      if (e.event === 'connected') app.online = true;
      else if (e.event === 'disconnected') app.online = false;
      else if (e.event === 'settings.updated') loadSettings().catch(() => {});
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

  whenSignedOut(() => {
    if (phase === 'ready') {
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
      { id: 'floor', label: 'Tables', icon: 'tables', path: '/' },
      { id: 'bills', label: 'Bills', icon: 'bills', path: '/bills' },
      app.settings?.features?.reports_enabled ? { id: 'reports', label: 'Reports', icon: 'reports', path: '/reports' } : null,
      isOwner() ? { id: 'menu', label: 'Menu', icon: 'menu', path: '/menu' } : null,
      { id: 'settings', label: 'Settings', icon: 'settings', path: '/settings' },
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
{:else if phase === 'locked'}
  <Recover onunlocked={boot} />
{:else if phase === 'setup'}
  <Setup ondone={signedIn} />
{:else if phase === 'login'}
  <Login onsignedin={signedIn} />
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
      <nav>
        {#each nav as n (n.id)}
          <button class="nav" class:on={active === n.id} onclick={() => go(n.path)}>
            <Icon name={n.icon} size={19} /><span>{n.label}</span>
          </button>
        {/each}
      </nav>
      <div class="spacer"></div>
      {#if !app.online}
        <div class="badge warn" style="margin:0 12px 8px">Reconnecting…</div>
      {/if}
      <div class="who">
        <div class="avatar">{app.me?.name?.[0] ?? '?'}</div>
        <div class="grow">
          <div class="small">{app.me?.name}</div>
          <div class="faint small">{app.me?.role === 'owner' ? 'Owner' : 'Staff'}</div>
        </div>
        <button class="btn ghost icon" title="Lock (sign out)" onclick={lock}><Icon name="lock" /></button>
      </div>
    </aside>
    <main class="content">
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
  }
</style>
