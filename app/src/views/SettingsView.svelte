<script lang="ts">
  import { api, errorText, type AppStateView, type Profile, type Settings } from "../lib/api";

  let { app, onback, onmessage }: { app: AppStateView; onback: () => void; onmessage: (m: string) => void } = $props();

  const init = (() => structuredClone($state.snapshot(app.settings)) as Settings)();
  let s = $state<Settings>(init);
  let autoRestore = $state(init.autoRestoreDelaySecs !== null);
  let autoDelay = $state(init.autoRestoreDelaySecs ?? 20);
  let error = $state<string | null>(null);

  let profiles = $state<Profile[]>((() => structuredClone($state.snapshot(app.profiles)) as Profile[])());
  let profileErr = $state<Record<string, string>>({});

  async function saveSettings() {
    error = null;
    try {
      await api.updateSettings({ ...s, autoRestoreDelaySecs: autoRestore ? autoDelay : null });
      onmessage("Impostazioni salvate");
    } catch (e) {
      error = errorText(e);
    }
  }

  async function saveProfile(p: Profile) {
    try {
      await api.upsertProfile({ ...p, extraArgs: p.extraArgs.filter(Boolean) });
      profileErr = { ...profileErr, [p.id]: "" };
      onmessage(`Profilo ${p.name} salvato`);
    } catch (e) {
      profileErr = { ...profileErr, [p.id]: errorText(e) };
    }
  }

  async function deleteProfile(p: Profile) {
    try {
      await api.deleteProfile(p.id);
      profiles = profiles.filter((x) => x.id !== p.id);
    } catch (e) {
      profileErr = { ...profileErr, [p.id]: errorText(e) };
    }
  }

  function addProfile() {
    const base = profiles[0];
    profiles.push({
      id: `profilo-${profiles.length + 1}`,
      name: `profilo-${profiles.length + 1}`,
      claudeExe: base?.claudeExe ?? "",
      configDir: "",
      extraArgs: [],
      shell: "powershell",
    });
  }
</script>

<section class="settings">
  <div class="top">
    <button class="ghost" onclick={onback}>Torna ai progetti</button>
  </div>

  <h2>Avvio e ripristino</h2>
  <div class="grid">
    <label class="check"><input type="checkbox" bind:checked={s.autostart} /> Avvia con Windows (nella tray)</label>
    <label class="check"><input type="checkbox" bind:checked={autoRestore} /> Ripristina automaticamente dopo
      <input class="num" type="number" min="5" max="600" bind:value={autoDelay} disabled={!autoRestore} /> secondi senza risposta</label>
    <label>Attesa minima dopo il login
      <span><input class="num" type="number" min="0" max="300" bind:value={s.loginMinDelaySecs} /> s</span></label>
    <label>Attesa massima che i monitor siano pronti
      <span><input class="num" type="number" min="5" max="600" bind:value={s.loginMaxWaitSecs} /> s</span></label>
    <label>Salva le posizioni delle finestre ogni
      <span><input class="num" type="number" min="5" max="3600" bind:value={s.pollIntervalSecs} /> s</span></label>
  </div>

  <h2>Selettore rapido e notifiche</h2>
  <div class="grid">
    <label>Scorciatoia del selettore
      <input class="mono" bind:value={s.switcherHotkey} placeholder="Ctrl+Alt+Space" /></label>
    {#if app.hotkeyError}<p class="error">{app.hotkeyError}</p>{/if}
    <label class="check"><input type="checkbox" bind:checked={s.notifyWaiting} /> Notifica quando una sessione aspetta una risposta e la sua finestra non è in primo piano</label>
    <label>Profilo predefinito per i nuovi progetti
      <select bind:value={s.defaultProfileId}>
        {#each app.profiles as p (p.id)}<option value={p.id}>{p.name}</option>{/each}
      </select></label>
  </div>
  {#if error}<p class="error" role="alert">{error}</p>{/if}
  <div class="actions"><button class="primary" onclick={saveSettings}>Salva impostazioni</button></div>

  <h2>Profili di Claude</h2>
  <p class="muted">Ogni profilo avvia Claude con una propria cartella di configurazione, come fanno i comandi <span class="mono">claude-personal</span> e <span class="mono">claude-work</span>.</p>
  {#each profiles as p, i (i)}
    <div class="profile">
      <div class="pgrid">
        <label>Id <input class="mono" bind:value={p.id} /></label>
        <label>Nome <input bind:value={p.name} /></label>
        <label class="wide">Eseguibile di Claude <input class="mono" bind:value={p.claudeExe} /></label>
        <label class="wide">Cartella di configurazione (CLAUDE_CONFIG_DIR) <input class="mono" bind:value={p.configDir} /></label>
        <label>Shell
          <select bind:value={p.shell}><option value="powershell">Windows PowerShell 5.1</option><option value="pwsh">PowerShell 7</option></select></label>
        <label>Argomenti aggiuntivi
          <input class="mono" value={p.extraArgs.join(" ")} oninput={(e) => (p.extraArgs = e.currentTarget.value.split(/\s+/))} /></label>
      </div>
      {#if app.profiles.find((x) => x.id === p.id)?.problem}<p class="error">{app.profiles.find((x) => x.id === p.id)?.problem}</p>{/if}
      {#if profileErr[p.id]}<p class="error">{profileErr[p.id]}</p>{/if}
      <div class="actions">
        <button class="danger ghost" onclick={() => deleteProfile(p)}>Elimina</button>
        <button onclick={() => saveProfile(p)}>Salva profilo</button>
      </div>
    </div>
  {/each}
  <button onclick={addProfile}>Aggiungi profilo</button>

  <h2>Dati</h2>
  <p class="muted">Configurazione e posizioni salvate sono in <span class="mono">{app.dataDir}</span>. L'app non modifica le impostazioni di Claude Code né quelle di Windows Terminal.</p>
</section>

<style>
  .settings { padding: 8px 24px 32px; overflow: auto; height: 100%; max-width: 860px; }
  .top { margin-bottom: 4px; }
  h2 { font: 600 15px/1.3 var(--font-display); margin: 22px 0 10px; }
  .grid { display: grid; gap: 10px; }
  .grid > label { display: flex; align-items: center; justify-content: space-between; gap: 12px; }
  .grid > label.check { justify-content: flex-start; }
  .num { width: 76px; }
  .actions { display: flex; justify-content: flex-end; gap: 8px; margin-top: 10px; }
  .profile { border: 1px solid var(--line); border-radius: var(--radius); padding: 12px; margin-bottom: 10px; background: var(--surface); }
  .pgrid { display: grid; grid-template-columns: 1fr 1fr; gap: 8px 12px; }
  .pgrid label { display: grid; gap: 4px; color: var(--muted); font-size: 12.5px; }
  .pgrid label > :global(input), .pgrid label > :global(select) { color: var(--ink); font-size: 13.5px; }
  .pgrid .wide { grid-column: 1 / -1; }
  .error { color: var(--danger); margin: 4px 0; }
  p { max-width: 72ch; }
</style>
