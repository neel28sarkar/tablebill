<script lang="ts">
  import { receiptHtml, previewStyle, type Receipt } from '../lib/print';
  let { receipt, width = 300 }: { receipt: Receipt; width?: number } = $props();
</script>

<div class="paper">
  <div class="receipt" style={previewStyle(receipt, width - 24)}>{@html receiptHtml(receipt)}</div>
</div>

<style>
  .paper {
    background: #fff;
    padding: 16px 12px 22px;
    border-radius: 2px;
    box-shadow: 0 1px 4px rgba(0, 0, 0, 0.15);
    display: inline-block;
    position: relative;
    -webkit-mask: linear-gradient(#000 0 0) top / 100% calc(100% - 8px) no-repeat,
      conic-gradient(from -45deg at bottom, #0000, #000 1deg 89deg, #0000 90deg) bottom / 12px 8px repeat-x;
    mask: linear-gradient(#000 0 0) top / 100% calc(100% - 8px) no-repeat,
      conic-gradient(from -45deg at bottom, #0000, #000 1deg 89deg, #0000 90deg) bottom / 12px 8px repeat-x;
  }
</style>
