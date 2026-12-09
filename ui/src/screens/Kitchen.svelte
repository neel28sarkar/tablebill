<script lang="ts">
  // Kitchen screen: a tablet in the kitchen shows every KOT as it arrives.
  // The cook taps Ready; waiters and the counter are told straight away.
  import { onMount, onDestroy } from 'svelte';
  import { api } from '../lib/api';
  import { app, fail } from '../lib/app.svelte';
  import Icon from '../components/Icon.svelte';

  let { onsignout = null, business = '' }: { onsignout?: (() => void) | null; business?: string } = $props();

  type Line = { name: string; qty: number; note: string };
  type Ticket = { id: number; order_id: number; kot_no: number; place: string; takeaway: boolean; lines: Line[]; sent_by: string; created_at: string; status: string; ready_at: string | null };

  let tickets = $state<Ticket[]>([]);
  let loaded = $state(false);
  let now = $state(Date.now());
  let started = $state(false);
  let sound = $state(true);
  let fresh = $state<Set<number>>(new Set());
  const cooking = $derived(tickets.filter((t) => t.status === 'new'));
  const ready = $derived(tickets.filter((t) => t.status === 'ready'));
  const kitchenOnly = $derived(app.me?.role === 'kitchen');

  try {
    sound = localStorage.getItem('tablebill.kitchenSound') !== 'off';
  } catch {}

  async function load(chime = false) {
    try {
      const before = new Set(tickets.map((t) => t.id));
      const list: Ticket[] = await api.get('/kitchen');
      const added = list.filter((t) => t.status === 'new' && !before.has(t.id)).map((t) => t.id);
      tickets = list;
      if (loaded && added.length) {
        fresh = new Set([...fresh, ...added]);
        setTimeout(() => {
          const f = new Set(fresh);
          added.forEach((id) => f.delete(id));
          fresh = f;
        }, 8000);
        if (chime) ding();
      }
      loaded = true;
    } catch (e) {
      fail(e);
    }
  }

  async function setStatus(t: Ticket, status: string) {
    try {
      await api.post(`/kitchen/${t.id}/status`, { status });
      load();
    } catch (e) {
      fail(e);
    }
  }

  // ---- chime (made in code; no sound file) ----
  let ctx: AudioContext | null = null;
  function ding() {
    try {
      navigator.vibrate?.([120, 60, 120]);
    } catch {}
    if (!sound || !ctx) return;
    const t0 = ctx.currentTime;
    for (const [i, f] of [880, 1320].entries()) {
      const o = ctx.createOscillator();
      const g = ctx.createGain();
      o.type = 'sine';
      o.frequency.value = f;
      g.gain.setValueAtTime(0.0001, t0 + i * 0.18);
      g.gain.exponentialRampToValueAtTime(0.5, t0 + i * 0.18 + 0.02);
      g.gain.exponentialRampToValueAtTime(0.0001, t0 + i * 0.18 + 0.35);
      o.connect(g).connect(ctx.destination);
      o.start(t0 + i * 0.18);
      o.stop(t0 + i * 0.18 + 0.4);
    }
  }
  function toggleSound() {
    sound = !sound;
    try {
      localStorage.setItem('tablebill.kitchenSound', sound ? 'on' : 'off');
    } catch {}
    if (sound) ding();
  }

  // ---- keep the screen on during service ----
  let lock: any = null;
  async function keepAwake() {
    try {
      lock = await (navigator as any).wakeLock?.request('screen');
    } catch {}
  }
  function onVisible() {
    if (document.visibilityState === 'visible' && started) {
      keepAwake();
      load();
    }
  }

  async function start() {
    started = true;
    try {
      ctx = new (window.AudioContext || (window as any).webkitAudioContext)();
      await ctx.resume();
    } catch {}
    keepAwake();
    if (kitchenOnly) {
      try {
        await document.documentElement.requestFullscreen?.();
      } catch {}
    }
  }

  function onEvent(e: Event) {
    const ev = (e as CustomEvent).detail?.event as string;
    if (!ev) return;
    if (ev === 'kot.sent') load(true);
    else if (ev.startsWith('kot.') || ev === 'order.updated' || ev === 'connected') load();
  }

  let clock: ReturnType<typeof setInterval>;
  let poll: ReturnType<typeof setInterval>;
  onMount(() => {
    load();
    clock = setInterval(() => (now = Date.now()), 1000);
    // Safety net if a live update is ever missed.
    poll = setInterval(() => load(true), 30000);
    window.addEventListener('tablebill', onEvent);
    document.addEventListener('visibilitychange', onVisible);
    if (!kitchenOnly) started = true;
  });
  onDestroy(() => {
    clearInterval(clock);
    clearInterval(poll);
    window.removeEventListener('tablebill', onEvent);
    document.removeEventListener('visibilitychange', onVisible);
    lock?.release?.().catch?.(() => {});
    ctx?.close().catch(() => {});
  });

  function waited(t: Ticket) {
    const s = Math.max(0, Math.floor((now - new Date(t.created_at).getTime()) / 1000));
    const m = Math.floor(s / 60);
    return { text: m >= 60 ? `${Math.floor(m / 60)}h ${m % 60}m` : `${m}:${String(s % 60).padStart(2, '0')}`, level: m >= 25 ? 'late' : m >= 15 ? 'slow' : '' };
  }
  const timeOf = (iso: string) => new Date(iso).toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' });
</script>

<div class="kitchen" class:fullpage={kitchenOnly}>
  <header class="khead">
    <Icon name="kitchen" size={26} />
    <div class="grow">
      <div class="ktitle">Kitchen{business ? ' · ' + business : ''}</div>
      <div class="muted small">{cooking.length} cooking · {ready.length} ready</div>
    </div>
    {#if !app.online}<span class="badge warn">Reconnecting…</span>{/if}
    <span class="kclock">{new Date(now).toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' })}</span>
    <button class="btn ghost icon" title={sound ? 'Sound on' : 'Sound off'} onclick={toggleSound}>
      <span style:opacity={sound ? 1 : 0.4}><Icon name="note" /></span>
    </button>
    {#if onsignout}<button class="btn ghost icon" title="Sign out" onclick={onsignout}><Icon name="lock" /></button>{/if}
  </header>

  {#if !loaded}
    <div class="center-screen"><div class="spinner"></div></div>
  {:else if cooking.length === 0 && ready.length === 0}
    <div class="empty"><div class="big">🍳</div><p>No orders right now.</p><p class="faint small">New KOTs appear here by themselves{sound ? ' with a chime' : ''}.</p></div>
  {:else}
    <section class="kgrid">
      {#each cooking as t (t.id)}
        {@const w = waited(t)}
        <article class="kot {w.level}" class:fresh={fresh.has(t.id)}>
          <div class="kot-top">
            <div class="place">{t.place}</div>
            <div class="wait {w.level}">{w.text}</div>
          </div>
          <div class="tags">
            <span class="badge">KOT {t.kot_no}</span>
            {#if t.kot_no > 1}<span class="badge busy">ADD</span>{/if}
            {#if t.takeaway}<span class="badge warn">TAKEAWAY</span>{/if}
          </div>
          <ul class="lines">
            {#each t.lines as l}
              <li class:cancel={l.qty < 0}>
                <span class="q">{l.qty < 0 ? 'CANCEL ' + -l.qty : l.qty}×</span>
                <span class="n">{l.name}{#if l.note}<em>{l.note}</em>{/if}</span>
              </li>
            {/each}
          </ul>
          <div class="kot-foot">
            <span class="faint small">{timeOf(t.created_at)} · {t.sent_by}</span>
            <button class="btn primary ready" onclick={() => setStatus(t, 'ready')}><Icon name="check" />Ready</button>
          </div>
        </article>
      {/each}
    </section>
    {#if ready.length}
      <h3 class="ready-h">Ready</h3>
      <section class="kready">
        {#each ready as t (t.id)}
          <div class="rcard">
            <div class="grow"><b>{t.place}</b> <span class="faint small">KOT {t.kot_no} · ready {t.ready_at ? timeOf(t.ready_at) : ''}</span></div>
            <button class="btn ghost" onclick={() => setStatus(t, 'new')}>Undo</button>
            <button class="btn" onclick={() => setStatus(t, 'served')}>Served</button>
          </div>
        {/each}
      </section>
    {/if}
  {/if}

  {#if !started}
    <button class="kstart" onclick={start}>
      <Icon name="kitchen" size={48} />
      <b>Tap to start the kitchen screen</b>
      <span>Turns on the chime and keeps the screen awake</span>
    </button>
  {/if}
</div>

<style>
  .kitchen { display: flex; flex-direction: column; gap: 14px; min-height: 100%; }
  .kitchen.fullpage { min-height: 100vh; min-height: 100dvh; padding: 14px; padding-top: max(14px, env(safe-area-inset-top)); background: var(--bg); }
  .khead { display: flex; align-items: center; gap: 12px; }
  .ktitle { font: 600 20px/1.2 var(--font-display); }
  .kclock { font: 600 20px var(--font-display); font-variant-numeric: tabular-nums; }
  .kgrid { display: grid; grid-template-columns: repeat(auto-fill, minmax(260px, 1fr)); gap: 12px; align-items: start; }
  .kot { background: var(--surface); border: 1px solid var(--border); border-top: 6px solid var(--accent); border-radius: var(--r-lg); box-shadow: var(--shadow-card); padding: 12px 14px; display: flex; flex-direction: column; gap: 8px; }
  .kot.slow { border-top-color: var(--warn); }
  .kot.late { border-top-color: var(--danger); }
  .kot.fresh { animation: pop 1s ease 3; }
  @keyframes pop { 50% { box-shadow: 0 0 0 4px var(--accent); box-shadow: 0 0 0 4px color-mix(in srgb, var(--accent) 45%, transparent); } }
  .kot-top { display: flex; align-items: baseline; gap: 8px; }
  .place { font: 700 24px/1.15 var(--font-display); flex: 1; }
  .wait { font: 600 18px var(--font-display); font-variant-numeric: tabular-nums; color: var(--text-2); }
  .wait.slow { color: var(--warn); }
  .wait.late { color: var(--danger); }
  .tags { display: flex; gap: 6px; flex-wrap: wrap; }
  .lines { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; gap: 6px; }
  .lines li { display: flex; gap: 8px; font-size: 19px; line-height: 1.3; }
  .lines .q { font-weight: 700; min-width: 2.2em; }
  .lines .n { flex: 1; }
  .lines em { display: block; font-size: 15px; color: var(--warn); font-style: normal; font-weight: 600; }
  .lines li.cancel { color: var(--danger); text-decoration: line-through; }
  .lines li.cancel .q { text-decoration: none; }
  .kot-foot { display: flex; align-items: center; gap: 8px; justify-content: space-between; margin-top: 4px; }
  .ready { padding: 12px 18px; font-size: 16px; }
  .ready-h { margin: 8px 0 0; }
  .kready { display: flex; flex-direction: column; gap: 6px; }
  .rcard { display: flex; align-items: center; gap: 8px; background: var(--surface); border: 1px solid var(--border); border-radius: var(--r-md); padding: 8px 12px; }
  .kstart { position: fixed; inset: 0; z-index: 50; display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 10px; border: 0; background: var(--bg); background: color-mix(in srgb, var(--bg) 92%, transparent); color: var(--text); font: inherit; font-size: 20px; cursor: pointer; }
  .kstart span { color: var(--text-2); font-size: 15px; }
</style>
