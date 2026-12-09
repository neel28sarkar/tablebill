<script lang="ts">
  import { onMount } from 'svelte';
  import { api } from '../lib/api';
  import { app } from '../lib/app.svelte';
  import Icon from '../components/Icon.svelte';

  let { onsignedin }: { onsignedin: (token: string) => void } = $props();
  let users = $state<{ id: number; name: string }[]>([]);
  let chosen = $state<{ id: number; name: string } | null>(null);
  let pin = $state('');
  let error = $state('');
  let busy = $state(false);

  onMount(async () => {
    try {
      users = await api.get('/login-users');
      if (users.length === 1) chosen = users[0];
    } catch (e: any) {
      error = e.message;
    }
  });

  async function submit() {
    if (!chosen || pin.length < 4) return;
    busy = true;
    error = '';
    try {
      const device = /mobile|android|iphone|ipad/i.test(navigator.userAgent) ? 'Phone/tablet' : 'Computer';
      const r = await api.post('/login', { user_id: chosen.id, pin, device });
      onsignedin(r.token);
    } catch (e: any) {
      error = e.message;
      pin = '';
    } finally {
      busy = false;
    }
  }
  function press(k: string) {
    error = '';
    if (k === '⌫') pin = pin.slice(0, -1);
    else if (pin.length < 8) pin += k;
    if (pin.length >= 4 && k === '✓') submit();
  }
  function key(e: KeyboardEvent) {
    if (!chosen) return;
    if (/^\d$/.test(e.key)) press(e.key);
    else if (e.key === 'Backspace') press('⌫');
    else if (e.key === 'Enter') submit();
    else if (e.key === 'Escape') (chosen = null), (pin = '');
  }
</script>

<svelte:window onkeydown={key} />

<div class="wrap">
  <div class="card panel">
    <div class="center" style="margin-bottom:18px">
      <img src="/icon.svg" alt="" width="48" height="48" />
      <h2 style="margin-top:8px">{app.status?.business_name || 'TableBill'}</h2>
    </div>
    {#if !chosen}
      <p class="muted center">Who is using TableBill?</p>
      <div class="people">
        {#each users as u (u.id)}
          <button class="person" onclick={() => (chosen = u)}>
            <span class="avatar">{u.name[0]}</span><span>{u.name}</span>
          </button>
        {/each}
      </div>
      {#if error}<p class="err center">{error}</p>{/if}
    {:else}
      <div class="center">
        <button class="btn ghost" onclick={() => ((chosen = null), (pin = ''))}><Icon name="back" />{chosen.name}</button>
        <p class="muted">Enter your PIN</p>
        <div class="dots" class:shake={!!error}>
          {#each Array(Math.max(4, pin.length)) as _, i}<span class:on={i < pin.length}></span>{/each}
        </div>
        <p class="err">{error || ' '}</p>
      </div>
      <div class="pad">
        {#each ['1', '2', '3', '4', '5', '6', '7', '8', '9', '⌫', '0', '✓'] as k}
          <button class="key" class:primary={k === '✓'} disabled={busy || (k === '✓' && pin.length < 4)} onclick={() => press(k)}>{k}</button>
        {/each}
      </div>
    {/if}
  </div>
</div>

<style>
  .wrap {
    min-height: 100%;
    display: grid;
    place-items: center;
    padding: 24px;
  }
  .panel {
    width: min(380px, 100%);
    padding: 28px;
  }
  .people {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(100px, 1fr));
    gap: 10px;
    margin-top: 12px;
  }
  .person {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 8px;
    padding: 14px 6px;
    border-radius: var(--r-lg);
    border: 1px solid var(--border);
    background: var(--surface-2);
    cursor: pointer;
    transition: transform 0.1s, background 0.1s;
  }
  .person:hover {
    background: var(--surface-hover);
  }
  .person:active {
    transform: scale(0.97);
  }
  .avatar {
    width: 46px;
    height: 46px;
    border-radius: 50%;
    background: var(--accent);
    color: var(--accent-text);
    display: grid;
    place-items: center;
    font-size: 1.3em;
    font-weight: 600;
  }
  .dots {
    display: flex;
    gap: 12px;
    justify-content: center;
    margin: 14px 0 6px;
  }
  .dots span {
    width: 13px;
    height: 13px;
    border-radius: 50%;
    border: 2px solid var(--text-3);
    transition: background 0.1s;
  }
  .dots span.on {
    background: var(--text);
    border-color: var(--text);
  }
  .shake {
    animation: shake 0.35s;
  }
  @keyframes shake {
    25% { transform: translateX(-8px); }
    50% { transform: translateX(8px); }
    75% { transform: translateX(-4px); }
  }
  .err {
    color: var(--danger);
    min-height: 1.4em;
    font-size: 0.9em;
  }
  .pad {
    display: grid;
    grid-template-columns: repeat(3, 1fr);
    gap: 10px;
  }
  .key {
    height: 58px;
    font-size: 1.35em;
    border-radius: var(--r-lg);
    border: 1px solid var(--border);
    background: var(--control);
    cursor: pointer;
    transition: background 0.08s, transform 0.06s;
  }
  .key:hover {
    background: var(--surface-hover);
  }
  .key:active {
    transform: scale(0.96);
    background: var(--surface-press);
  }
  .key.primary {
    background: var(--accent);
    color: var(--accent-text);
    border-color: transparent;
  }
  .key:disabled {
    opacity: 0.4;
  }
</style>
