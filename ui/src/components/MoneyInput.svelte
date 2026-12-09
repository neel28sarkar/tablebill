<script lang="ts">
  import { toPaise, fromPaise } from '../lib/format';
  // Value is paise; the box shows rupees.
  let { value = $bindable(0), placeholder = '0', id = '' }: { value?: number; placeholder?: string; id?: string } = $props();
  let text = $state(value ? fromPaise(value) : '');
  $effect(() => {
    const p = toPaise(text || '0');
    if (p !== null && p !== value) value = p;
  });
</script>

<div class="money">
  <span>₹</span>
  <input class="field num" {id} inputmode="decimal" {placeholder} bind:value={text} />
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
    pointer-events: none;
  }
  .money input {
    padding-left: 24px;
  }
</style>
