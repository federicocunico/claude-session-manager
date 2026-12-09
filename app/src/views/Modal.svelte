<script lang="ts">
  import type { Snippet } from "svelte";

  let { title, onclose, children, footer, wide = false }: {
    title: string;
    onclose: () => void;
    children: Snippet;
    footer?: Snippet;
    wide?: boolean;
  } = $props();

  let dlg: HTMLDialogElement;
  $effect(() => {
    dlg.showModal();
  });
</script>

<dialog bind:this={dlg} class:wide onclose={onclose} onkeydown={(e) => e.key === "Escape" && onclose()}>
  <header><h2>{title}</h2></header>
  <div class="body">{@render children()}</div>
  {#if footer}<footer>{@render footer()}</footer>{/if}
</dialog>

<style>
  dialog {
    width: min(560px, 92vw);
    max-height: 86vh;
    padding: 0;
    border: 1px solid var(--line);
    border-radius: 10px;
    background: var(--surface);
    color: var(--ink);
    display: flex;
    flex-direction: column;
    box-shadow: 0 18px 50px rgb(0 0 0 / 0.28);
  }
  dialog.wide { width: min(780px, 94vw); }
  dialog::backdrop { background: rgb(10 14 20 / 0.42); }
  header { padding: 16px 20px 4px; }
  h2 { margin: 0; font: 600 17px/1.3 var(--font-display); }
  .body { padding: 12px 20px; overflow: auto; flex: 1; }
  footer {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
    padding: 12px 20px 16px;
    border-top: 1px solid var(--line);
  }
</style>
