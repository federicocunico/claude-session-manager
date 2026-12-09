<script lang="ts">
  import { onMount } from "svelte";
  import { listen } from "@tauri-apps/api/event";
  import { api, errorText, onStateChanged, type Progress, type Summary } from "../lib/api";

  let count = $state<number | null>(null);
  let delay = $state<number | null>(null);
  let remaining = $state<number | null>(null);
  let progress = $state<Progress | null>(null);
  let summary = $state<Summary | null>(null);
  let error = $state<string | null>(null);
  let timer: ReturnType<typeof setInterval> | undefined;

  async function load() {
    const [n, st] = await Promise.all([api.restorePrompt(), api.getState()]);
    if (n !== null) count = n;
    if (delay === null && st.settings.autoRestoreDelaySecs !== null && !progress && !summary) {
      delay = st.settings.autoRestoreDelaySecs;
      remaining = delay;
      timer = setInterval(() => {
        if (remaining === null) return;
        remaining -= 1;
        if (remaining <= 0) restore();
      }, 1000);
    }
  }

  function stopCountdown() {
    clearInterval(timer);
    remaining = null;
  }

  async function restore() {
    stopCountdown();
    try {
      await api.startRestore();
    } catch (e) {
      error = errorText(e);
    }
  }

  async function later() {
    stopCountdown();
    await api.dismissRestorePrompt();
  }

  onMount(() => {
    load();
    const un = [
      onStateChanged(() => api.restorePrompt().then((n) => n !== null && (count = n))),
      listen<Progress>("restore-progress", (e) => (progress = e.payload)),
      listen<Summary>("restore-done", (e) => {
        progress = null;
        summary = e.payload;
        if (summary.failed.length === 0) setTimeout(() => api.dismissRestorePrompt(), 3500);
      }),
    ];
    return () => {
      clearInterval(timer);
      un.forEach((p) => p.then((f) => f()));
    };
  });
</script>

<div class="card" role="dialog" aria-labelledby="ttl">
  {#if summary}
    <h1 id="ttl">{summary.restored} {summary.restored === 1 ? "sessione ripristinata" : "sessioni ripristinate"}</h1>
    {#if summary.failed.length}
      <ul class="failed">
        {#each summary.failed as f (f.projectId)}<li><strong>{f.title}</strong>: {f.reason}</li>{/each}
      </ul>
    {:else}
      <p class="muted">{summary.cancelled ? `${summary.skipped} non avviate perché hai annullato.` : "Le finestre tornano dove le avevi lasciate."}</p>
    {/if}
    <div class="row"><button onclick={() => api.dismissRestorePrompt()}>Chiudi</button></div>
  {:else if progress}
    <h1 id="ttl">Apro {progress.title}</h1>
    <p class="muted">{progress.index + 1} di {progress.total}</p>
    <div class="track"><div class="fill" style:width="{((progress.index + (progress.outcome ? 1 : 0.4)) / progress.total) * 100}%"></div></div>
    <div class="row"><button onclick={() => api.cancelRestore()}>Interrompi</button></div>
  {:else}
    <h1 id="ttl">Riaprire {count ?? "le"} {count === 1 ? "sessione" : "sessioni"} di Claude?</h1>
    <p class="muted">
      {#if remaining !== null}Si riaprono da sole tra {remaining} s.{:else}Ogni sessione riprende la sua conversazione nella posizione salvata.{/if}
    </p>
    {#if error}<p class="error">{error}</p>{/if}
    <div class="row">
      <button onclick={later}>Non ora</button>
      <button class="primary" onclick={restore}>Riapri</button>
    </div>
  {/if}
</div>

<style>
  .card {
    height: 100vh;
    padding: 16px 18px;
    display: flex;
    flex-direction: column;
    gap: 6px;
    background: var(--surface);
    border: 1px solid var(--line);
    border-top: 3px solid var(--waiting);
    border-radius: 10px;
  }
  h1 { font: 600 16px/1.3 var(--font-display); margin: 0; }
  p { margin: 0; }
  .row { display: flex; justify-content: flex-end; gap: 8px; margin-top: auto; }
  .track { height: 6px; border-radius: 3px; background: var(--surface-2); overflow: hidden; }
  .fill { height: 100%; background: var(--working); transition: width 0.3s ease; }
  .failed { margin: 0; padding-left: 18px; max-height: 70px; overflow: auto; font-size: 12.5px; }
  .error { color: var(--danger); }
</style>
