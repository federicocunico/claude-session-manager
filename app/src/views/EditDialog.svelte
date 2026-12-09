<script lang="ts">
  import Modal from "./Modal.svelte";
  import { api, errorText, TAB_COLORS, type Profile, type Project, type ResumeStrategy } from "../lib/api";

  let { project, profiles, onclose }: { project: Project; profiles: Profile[]; onclose: () => void } = $props();

  // Form fields start from the project being edited (the dialog is recreated per project).
  const initial = (() => project)();
  let title = $state(initial.title);
  let path = $state(initial.path);
  let color = $state<string | null>(initial.color);
  let profileId = $state(initial.profileId);
  let resume = $state<ResumeStrategy>(initial.resume);
  let extraArgs = $state(initial.extraArgs.map(quote).join(" "));
  let error = $state<string | null>(null);
  let saving = $state(false);

  function quote(a: string) {
    return /\s/.test(a) ? `"${a}"` : a;
  }

  /** Splits on whitespace, keeping "quoted strings" together. */
  function parseArgs(s: string): string[] {
    return [...s.matchAll(/"([^"]*)"|(\S+)/g)].map((m) => m[1] ?? m[2]);
  }

  async function browse() {
    const picked = await api.pickFolders();
    if (picked.length > 0) path = picked[0];
  }

  async function save() {
    saving = true;
    error = null;
    try {
      await api.updateProject(project.id, {
        title,
        path,
        profileId,
        resume,
        extraArgs: parseArgs(extraArgs),
        ...(color ? { color } : { clearColor: true }),
      });
      onclose();
    } catch (e) {
      error = errorText(e);
    } finally {
      saving = false;
    }
  }
</script>

<Modal title="Modifica progetto" {onclose}>
  <form id="edit" class="form" onsubmit={(e) => { e.preventDefault(); save(); }}>
    <label>
      <span>Titolo della finestra</span>
      <input bind:value={title} required />
    </label>
    <label>
      <span>Cartella</span>
      <div class="row">
        <input class="mono grow" bind:value={path} required />
        <button type="button" onclick={browse}>Sfoglia…</button>
      </div>
    </label>
    <fieldset>
      <legend>Colore della tab</legend>
      <div class="swatches">
        <button type="button" class="swatch none" class:sel={!color} onclick={() => (color = null)} aria-label="Nessun colore"></button>
        {#each TAB_COLORS as c (c)}
          <button type="button" class="swatch" class:sel={color?.toUpperCase() === c} style:--c={c} onclick={() => (color = c)} aria-label={c}></button>
        {/each}
        <input class="custom" type="color" value={color ?? "#3D6FD8"} oninput={(e) => (color = e.currentTarget.value.toUpperCase())} aria-label="Colore personalizzato" />
      </div>
    </fieldset>
    <div class="two">
      <label>
        <span>Profilo</span>
        <select bind:value={profileId}>
          {#each profiles as p (p.id)}<option value={p.id}>{p.name}</option>{/each}
        </select>
      </label>
      <label>
        <span>All'avvio</span>
        <select bind:value={resume}>
          <option value="last">Riprendi l'ultima conversazione</option>
          <option value="continue">Continua la più recente (--continue)</option>
          <option value="new">Nuova conversazione</option>
        </select>
      </label>
    </div>
    <label>
      <span>Argomenti aggiuntivi per Claude</span>
      <input class="mono" bind:value={extraArgs} placeholder="--model opus --permission-mode plan" />
    </label>
    {#if error}<p class="error" role="alert">{error}</p>{/if}
  </form>
  {#snippet footer()}
    <button type="button" onclick={onclose}>Annulla</button>
    <button type="submit" form="edit" class="primary" disabled={saving}>Salva</button>
  {/snippet}
</Modal>

<style>
  .form { display: grid; gap: 14px; }
  label, fieldset { display: grid; gap: 5px; margin: 0; }
  fieldset { border: 0; padding: 0; }
  label > span, legend { color: var(--muted); font-size: 12.5px; padding: 0; }
  .row { display: flex; gap: 8px; }
  .grow { flex: 1; min-width: 0; }
  .two { display: grid; grid-template-columns: 1fr 1.4fr; gap: 12px; }
  .swatches { display: flex; gap: 6px; align-items: center; flex-wrap: wrap; }
  .swatch { width: 26px; height: 26px; padding: 0; border-radius: 50%; background: var(--c); border: 2px solid transparent; }
  .swatch:hover:not(:disabled) { background: var(--c); filter: brightness(1.1); }
  .swatch.none { background: linear-gradient(135deg, transparent 45%, var(--muted) 45% 55%, transparent 55%); border-color: var(--line); }
  .swatch.sel { outline: 2px solid var(--ink); outline-offset: 2px; }
  .custom { width: 34px; height: 28px; padding: 2px; }
  .error { color: var(--danger); margin: 0; }
</style>
