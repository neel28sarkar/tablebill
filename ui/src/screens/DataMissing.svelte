<script lang="ts">
  // The chosen data folder isn't there (an external drive not plugged in, or
  // the folder was moved). TableBill waits instead of starting with empty data.
  import { api } from '../lib/api';
  import { app } from '../lib/app.svelte';
  import Icon from '../components/Icon.svelte';
  let { onfound }: { onfound: () => void } = $props();
  let error = $state('');
  let busy = $state(false);
  let confirmStandard = $state(false);
  async function retry() {
    busy = true;
    error = '';
    try {
      await api.post('/system/data-folder/retry');
      onfound();
    } catch (e: any) {
      error = e.message;
    } finally {
      busy = false;
    }
  }
  async function useStandard() {
    busy = true;
    error = '';
    try {
      await api.post('/system/data-folder/standard');
      onfound();
    } catch (e: any) {
      error = e.message;
    } finally {
      busy = false;
    }
  }
</script>

<div class="wrap">
  <div class="card panel stack">
    <h2>TableBill can't find its data</h2>
    {#if app.status?.local}
      <p>TableBill keeps its data in this folder, which isn't available right now:</p>
      <p class="mono path">{app.status?.data_missing}</p>
      <p>If it is on a USB or external drive, plug it in, then press <b>Try again</b>. Nothing has been changed or lost.</p>
      {#if error}<p style="color:var(--danger)">{error}</p>{/if}
      <div class="row wrap">
        <button class="btn primary" disabled={busy} onclick={retry}><Icon name="refresh" />Try again</button>
        <span class="spacer"></span>
        <button class="btn ghost" disabled={busy} onclick={() => (confirmStandard = !confirmStandard)}>The folder is gone…</button>
      </div>
      {#if confirmStandard}
        <div class="card pad warnbox stack">
          <p>TableBill will use the standard folder on this computer instead. If that folder is empty, you set TableBill up again and then restore your latest backup (Settings → Backup &amp; security → Restore). You'll need your recovery key.</p>
          <div class="row"><span class="spacer"></span><button class="btn danger" disabled={busy} onclick={useStandard}>Use the standard folder</button></div>
        </div>
      {/if}
    {:else}
      <p>TableBill isn't ready on the main computer yet. Please check the main computer.</p>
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
    width: min(560px, 100%);
    padding: 28px;
  }
  .path {
    padding: 10px 12px;
    border-radius: var(--r-md);
    background: var(--surface-2);
    word-break: break-all;
  }
</style>
