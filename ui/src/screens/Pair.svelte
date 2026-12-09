<script lang="ts">
  // A phone or tablet asks the owner for permission to use TableBill.
  import { onMount, onDestroy } from 'svelte';
  import { api, getDeviceKey, setDeviceKey } from '../lib/api';
  import Icon from '../components/Icon.svelte';

  let { onapproved }: { onapproved: () => void } = $props();

  function guessName() {
    const ua = navigator.userAgent;
    if (/iPad/.test(ua) || (/Macintosh/.test(ua) && 'ontouchend' in document)) return 'iPad';
    if (/iPhone/.test(ua)) return 'iPhone';
    const m = ua.match(/Android [\d.]+; ([^;)]+?)(?: Build|\))/);
    return m ? m[1].trim().slice(0, 30) : 'Phone';
  }

  let name = $state('');
  let code = $state('');
  let step = $state<'ask' | 'waiting' | 'refused'>('ask');
  let error = $state('');
  let busy = $state(false);
  let timer: ReturnType<typeof setInterval> | null = null;

  async function ask() {
    error = '';
    busy = true;
    try {
      const r = await api.post('/devices/request', { name: name.trim() || guessName() });
      setDeviceKey(r.key);
      code = r.code;
      try {
        localStorage.setItem('tablebill.deviceCode', r.code);
      } catch {}
      step = 'waiting';
      poll();
    } catch (e: any) {
      error = e.message;
    } finally {
      busy = false;
    }
  }

  function poll() {
    timer && clearInterval(timer);
    timer = setInterval(check, 2000);
  }
  async function check() {
    try {
      const r = await api.get('/devices/check');
      if (r.status === 'approved') {
        timer && clearInterval(timer);
        onapproved();
      } else if (r.status !== 'pending') {
        timer && clearInterval(timer);
        setDeviceKey('');
        step = 'refused';
      }
    } catch {
      /* Wi-Fi hiccup: keep trying */
    }
  }

  onMount(() => {
    // Came back to the page while still waiting? Carry on waiting.
    if (getDeviceKey()) {
      try {
        code = localStorage.getItem('tablebill.deviceCode') || '';
      } catch {}
      step = 'waiting';
      check();
      poll();
    }
  });
  onDestroy(() => timer && clearInterval(timer));
</script>

<div class="center-screen">
  <div class="card pad stack pair" style="max-width:420px;width:100%">
    <div class="row" style="gap:10px"><img src="/icon.svg" alt="" width="32" height="32" /><h2 style="margin:0">Connect this phone</h2></div>
    {#if step === 'ask'}
      <p class="muted">For safety, the owner approves every phone and tablet once, on the counter computer.</p>
      <label class="lbl"><span>Name for this phone</span>
        <input class="field" bind:value={name} placeholder={"e.g. Ravi's phone, Kitchen tablet"} maxlength="40" />
      </label>
      {#if error}<p class="error-text">{error}</p>{/if}
      <button class="btn primary big" disabled={busy} onclick={ask}><Icon name="phone" />Ask for approval</button>
      <p class="hint"><Icon name="lock" size={14} /> The connection is encrypted.</p>
    {:else if step === 'waiting'}
      <p>Ask the owner to approve this phone on the counter computer. They will see this code:</p>
      <div class="pair-code" aria-label="Approval code">{code.split('').join(' ')}</div>
      <div class="row" style="gap:10px"><div class="spinner small"></div><span class="muted">Waiting for approval…</span></div>
      <button class="btn ghost" onclick={() => { setDeviceKey(''); step = 'ask'; }}>Start again</button>
    {:else}
      <p>This phone was not approved, or was removed by the owner.</p>
      <button class="btn primary" onclick={() => (step = 'ask')}>Ask again</button>
    {/if}
  </div>
</div>

<style>
  .pair-code {
    font: 700 44px/1.1 ui-monospace, Menlo, Consolas, monospace;
    letter-spacing: 6px;
    text-align: center;
    padding: 18px 0;
    border-radius: 14px;
    background: var(--bg-soft, rgba(127, 127, 127, 0.1));
  }
  .big {
    padding: 14px;
    font-size: 16px;
  }
</style>
