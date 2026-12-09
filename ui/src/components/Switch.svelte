<script lang="ts">
  let {
    checked = $bindable(false),
    label,
    hint = '',
    disabled = false,
    onchange,
  }: { checked?: boolean; label: string; hint?: string; disabled?: boolean; onchange?: (v: boolean) => void } = $props();
</script>

<label class="switch" class:disabled>
  <span class="grow">
    <span>{label}</span>
    {#if hint}<span class="hint" style="display:block">{hint}</span>{/if}
  </span>
  <input type="checkbox" bind:checked {disabled} onchange={() => onchange?.(checked)} />
  <span class="track"></span>
</label>

<style>
  .disabled {
    opacity: 0.5;
  }
</style>
