<script lang="ts">
  import { api } from '../lib/api';
  import { app } from '../lib/app.svelte';
  let { onunlocked }: { onunlocked: () => void } = $props();
  let key = $state('');
  let error = $state('');
  let busy = $state(false);
  async function unlock() {
    busy = true;
    error = '';
    try {
      await api.post('/recover', { recovery_key: key });
      onunlocked();
    } catch (e: any) {
      error = e.message;
    } finally {
      busy = false;
    }
  }
</script>

<div class="wrap">
  <div class="card panel stack">
    <h2>Unlock TableBill</h2>
    {#if app.status?.local}
      <p>TableBill's data on this computer is encrypted and its key was not found — for example after moving to a new computer or reinstalling.</p>
      <p>Type the <b>recovery key</b> you saved when TableBill was first set up.</p>
      <textarea class="field mono" rows="3" bind:value={key} placeholder="XXXXXXXX-XXXXXXXX-…"></textarea>
      {#if error}<p style="color:var(--danger)">{error}</p>{/if}
      <div class="row"><span class="spacer"></span><button class="btn primary" disabled={busy || key.length < 64} onclick={unlock}>Unlock</button></div>
    {:else}
      <p>TableBill is locked. Unlock it on the main computer first.</p>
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
    width: min(520px, 100%);
    padding: 28px;
  }
</style>
