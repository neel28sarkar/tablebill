<script lang="ts">
  // Extras for a menu item or a whole category: name + price rows.
  import Icon from './Icon.svelte';
  let { list = $bindable([]), hint = '' }: { list: { name: string; price: string }[]; hint?: string } = $props();
</script>

<div class="lbl">
  <span>Extras (optional)</span>
  {#each list as a, i}
    <div class="row">
      <input class="field" style="flex:1" bind:value={a.name} placeholder="e.g. Extra cheese" maxlength="30" />
      <div class="money" style="width:120px"><span>₹</span><input class="field num" inputmode="decimal" bind:value={a.price} placeholder="0" /></div>
      <button class="btn ghost icon" title="Remove" onclick={() => list.splice(i, 1)}><Icon name="close" /></button>
    </div>
  {/each}
  <button class="btn ghost" style="align-self:flex-start" disabled={list.length >= 30} onclick={() => list.push({ name: '', price: '' })}><Icon name="plus" />Add an extra</button>
  {#if hint}<p class="hint">{hint}</p>{/if}
</div>

<style>
  .money {
    position: relative;
  }
  .money span {
    position: absolute;
    left: 10px;
    top: 50%;
    transform: translateY(-50%);
    color: var(--text-3);
  }
  .money input {
    padding-left: 24px;
  }
</style>
