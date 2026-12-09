<script lang="ts">
  import { onMount } from "svelte";
  import { listen } from "@tauri-apps/api/event";
  import { getCurrentWebview } from "@tauri-apps/api/webview";
  import {
    api, errorText, onStateChanged, statusLabel,
    type AppStateView, type Progress, type Project, type Summary,
  } from "../lib/api";
  import MonitorMap from "./MonitorMap.svelte";
  import EditDialog from "./EditDialog.svelte";
  import ImportDialog from "./ImportDialog.svelte";
  import SettingsView from "./SettingsView.svelte";

  let app = $state<AppStateView | null>(null);
  let view = $state<"projects" | "settings">("projects");
  let editing = $state<Project | null>(null);
  let importing = $state<"open" | "history" | null>(null);
  let menuFor = $state<string | null>(null);
  let addMenu = $state(false);
  let message = $state<{ text: string; error: boolean } | null>(null);
  let progress = $state<Progress | null>(null);
  let summary = $state<Summary | null>(null);
  let busy = $state<Set<string>>(new Set());
  let linking = $state<string | null>(null);
  let dropHover = $state(false);

  // Reordering with the pointer (HTML5 drag & drop is taken by the webview's
  // file drop on Windows).
  let dragId = $state<string | null>(null);
  let dropIndex = $state<number | null>(null);
  let listEl = $state<HTMLElement>();

  async function reload() {
    try {
      app = await api.getState();
    } catch (e) {
      say(errorText(e), true);
    }
  }

  let msgTimer: ReturnType<typeof setTimeout> | undefined;
  function say(text: string, error = false) {
    message = { text, error };
    clearTimeout(msgTimer);
    msgTimer = setTimeout(() => (message = null), error ? 9000 : 4000);
  }

  async function run(id: string, label: string, f: () => Promise<unknown>) {
    busy = new Set(busy).add(id);
    try {
      await f();
    } catch (e) {
      say(`${label}: ${errorText(e)}`, true);
    } finally {
      const b = new Set(busy);
      b.delete(id);
      busy = b;
    }
  }

  onMount(() => {
    reload();
    const un = [
      onStateChanged(reload),
      listen<Progress>("restore-progress", (e) => {
        progress = e.payload;
        summary = null;
      }),
      listen<Summary>("restore-done", (e) => {
        progress = null;
        summary = e.payload;
      }),
      getCurrentWebview().onDragDropEvent(async (e) => {
        if (e.payload.type === "over" || e.payload.type === "enter") dropHover = true;
        else if (e.payload.type === "leave") dropHover = false;
        else if (e.payload.type === "drop") {
          dropHover = false;
          await addPaths(e.payload.paths);
        }
      }),
    ];
    const closeMenus = (e: MouseEvent) => {
      if (!(e.target as HTMLElement).closest(".menu-wrap")) {
        menuFor = null;
        addMenu = false;
      }
    };
    window.addEventListener("click", closeMenus);
    return () => {
      un.forEach((p) => p.then((f) => f()));
      window.removeEventListener("click", closeMenus);
    };
  });

  async function addPaths(paths: string[]) {
    if (paths.length === 0) return;
    try {
      const r = await api.addProjects(paths);
      const parts: string[] = [];
      if (r.added.length) parts.push(`${r.added.length} ${r.added.length === 1 ? "progetto aggiunto" : "progetti aggiunti"}`);
      if (r.duplicates.length) parts.push(`${r.duplicates.length} già ${r.duplicates.length === 1 ? "registrato" : "registrati"}`);
      if (r.errors.length) parts.push(r.errors.join("; "));
      say(parts.join(", "), r.errors.length > 0 && r.added.length === 0);
      highlight = r.duplicates[0] ?? r.added[0] ?? null;
      setTimeout(() => (highlight = null), 2500);
    } catch (e) {
      say(errorText(e), true);
    }
  }
  let highlight = $state<string | null>(null);

  async function pickAndAdd() {
    addMenu = false;
    await addPaths(await api.pickFolders());
  }

  async function launch(p: Project, forceNew = false) {
    menuFor = null;
    await run(p.id, p.title, async () => {
      const r = await api.launch(p.id, forceNew);
      if (r === "alreadyRunning") say(`${p.title} è già in esecuzione in un'altra finestra del terminale`);
    });
  }

  async function primary(p: Project) {
    if (p.windowOpen) await run(p.id, p.title, () => api.focus(p.id));
    else await launch(p);
  }

  async function link(p: Project) {
    menuFor = null;
    linking = p.id;
    try {
      await api.linkWindow(p.id);
      say(`Finestra collegata a ${p.title}`);
    } catch (e) {
      say(errorText(e), true);
    } finally {
      linking = null;
    }
  }

  async function remove(p: Project) {
    menuFor = null;
    await run(p.id, p.title, () => api.removeProject(p.id));
    say(`${p.title} rimosso dall'elenco${p.windowOpen ? " (la finestra resta aperta)" : ""}`);
  }

  async function startAll() {
    summary = null;
    const ok = await api.startRestore();
    if (!ok) say("Un avvio è già in corso", true);
  }

  async function repositionAll() {
    const [moved, failed] = await api.repositionAll();
    say(failed ? `${moved} finestre riposizionate, ${failed} senza posizione salvata` : `${moved} finestre riposizionate`);
  }

  async function saveLayout() {
    const n = await api.saveLayoutNow();
    say(n ? `Posizione di ${n} ${n === 1 ? "finestra salvata" : "finestre salvate"}` : "Nessuna finestra di sessione aperta");
  }

  function startDrag(e: PointerEvent, id: string) {
    dragId = id;
    (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
  }

  function moveDrag(e: PointerEvent) {
    if (!dragId || !listEl) return;
    const rows = [...listEl.querySelectorAll<HTMLElement>("[data-row]")];
    let idx = rows.length;
    for (let i = 0; i < rows.length; i++) {
      const r = rows[i].getBoundingClientRect();
      if (e.clientY < r.top + r.height / 2) {
        idx = i;
        break;
      }
    }
    dropIndex = idx;
  }

  async function endDrag() {
    if (dragId && dropIndex !== null && app) {
      const from = app.projects.findIndex((p) => p.id === dragId);
      const to = dropIndex > from ? dropIndex - 1 : dropIndex;
      if (to !== from) await api.moveProject(dragId, to).catch((e) => say(errorText(e), true));
    }
    dragId = null;
    dropIndex = null;
  }

  function keyMove(e: KeyboardEvent, p: Project, index: number) {
    if (!e.altKey || !app) return;
    if (e.key === "ArrowUp" && index > 0) api.moveProject(p.id, index - 1);
    else if (e.key === "ArrowDown" && index < app.projects.length - 1) api.moveProject(p.id, index + 1);
    else return;
    e.preventDefault();
  }

  const counts = $derived.by(() => {
    const ps = app?.projects ?? [];
    return {
      enabled: ps.filter((p) => p.enabled).length,
      open: ps.filter((p) => p.status !== "closed" || p.windowOpen).length,
      waiting: ps.filter((p) => p.status === "waiting").length,
    };
  });

  const profileName = (id: string) => app?.profiles.find((p) => p.id === id)?.name ?? id;
</script>

<div class="shell" class:drop={dropHover}>
  {#if app}
    {#if view === "settings"}
      <SettingsView {app} onback={() => (view = "projects")} onmessage={(m) => say(m)} />
    {:else}
      <header class="bar">
        <div class="lead">
          <h1>Sessioni</h1>
          <p class="muted summary">
            {#if app.projects.length}{counts.open} aperte su {app.projects.length}{:else}Nessuna sessione registrata{/if}{#if counts.waiting}, <strong class="waiting-text">{counts.waiting} in attesa</strong>{/if}
          </p>
        </div>
        <div class="tools">
          {#if app.projects.length > 0}
          <button class="primary" onclick={startAll} disabled={app.restoreRunning || counts.enabled === 0}>
            Avvia le {counts.enabled} abilitate
          </button>
          <button onclick={repositionAll}>Riposiziona tutte</button>
          <button onclick={saveLayout}>Salva layout ora</button>
          {/if}
          <div class="menu-wrap">
            <button onclick={() => (addMenu = !addMenu)} aria-haspopup="menu" aria-expanded={addMenu}>Aggiungi progetti</button>
            {#if addMenu}
              <div class="menu right" role="menu">
                <button role="menuitem" onclick={pickAndAdd}>Scegli cartelle…</button>
                <button role="menuitem" onclick={() => { addMenu = false; importing = "open"; }}>Importa le sessioni aperte</button>
                <button role="menuitem" onclick={() => { addMenu = false; importing = "history"; }}>Importa dallo storico di Claude</button>
              </div>
            {/if}
          </div>
          <button class="ghost" onclick={() => (view = "settings")}>Impostazioni</button>
        </div>
      </header>

      <div class="notices">
        {#each app.warnings as w (w)}
          <div class="notice warn"><span>{w}</span><button class="ghost" onclick={() => api.dismissWarning(w)}>Chiudi</button></div>
        {/each}
        {#if app.wtPersistedLayout.length}
          <div class="notice warn">
            <span>Windows Terminal è impostato per riaprire le finestre della sessione precedente: al login avresti finestre doppie.
              In Windows Terminal apri Impostazioni › Avvio e imposta «All'avvio di Terminale» su «Apri una scheda con il profilo predefinito».</span>
          </div>
        {/if}
        {#if app.hotkeyError}<div class="notice warn"><span>{app.hotkeyError}</span></div>{/if}
        {#if progress}
          <div class="notice progress" role="status">
            <span>Avvio di <strong>{progress.title}</strong> ({progress.index + 1} di {progress.total})</span>
            <div class="bar-track"><div class="bar-fill" style:width="{((progress.index + (progress.outcome ? 1 : 0.4)) / progress.total) * 100}%"></div></div>
            <button onclick={() => api.cancelRestore()}>Annulla</button>
          </div>
        {/if}
        {#if summary}
          <div class="notice" class:warn={summary.failed.length > 0} role="status">
            <span>
              {summary.restored} {summary.restored === 1 ? "avviata" : "avviate"}{#if summary.alreadyRunning}, {summary.alreadyRunning} già {summary.alreadyRunning === 1 ? "aperta" : "aperte"}{/if}{#if summary.cancelled}, {summary.skipped} non avviate (annullato){/if}.
              {#each summary.failed as f (f.projectId)}<br /><strong>{f.title}</strong>: {f.reason}{/each}
            </span>
            <button class="ghost" onclick={() => (summary = null)}>Chiudi</button>
          </div>
        {/if}
      </div>

      {#if app.projects.length > 0}
        <div class="mapbox">
          <MonitorMap monitors={app.monitors} projects={app.projects} onpick={primary} />
        </div>
      {/if}

      {#if app.projects.length === 0}
        <div class="empty">
          <h2>Nessun progetto</h2>
          <p class="muted">Aggiungi le cartelle in cui lavori con Claude: trascinale qui, sceglile dal disco oppure importa le sessioni che hai aperte adesso.</p>
          <div class="row">
            <button class="primary" onclick={() => (importing = "open")}>Importa le sessioni aperte</button>
            <button onclick={pickAndAdd}>Scegli cartelle…</button>
            <button onclick={() => (importing = "history")}>Importa dallo storico</button>
          </div>
        </div>
      {:else}
        <ul class="list" bind:this={listEl} aria-label="Progetti">
          {#each app.projects as p, i (p.id)}
            {#if dropIndex === i && dragId}<li class="drop-line" aria-hidden="true"></li>{/if}
            <li
              data-row
              class="item"
              class:disabled={!p.enabled}
              class:dragging={dragId === p.id}
              class:flash={highlight === p.id}
              style:--c={p.color ?? "transparent"}
            >
              <button
                class="handle ghost"
                aria-label="Sposta {p.title} (Alt+frecce)"
                onpointerdown={(e) => startDrag(e, p.id)}
                onpointermove={moveDrag}
                onpointerup={endDrag}
                onkeydown={(e) => keyMove(e, p, i)}
              >⋮⋮</button>
              <input
                type="checkbox"
                checked={p.enabled}
                title={p.enabled ? "Incluso in «Avvia» e nel ripristino" : "Escluso da «Avvia» e dal ripristino"}
                aria-label="Abilita {p.title}"
                onchange={(e) => api.setEnabled(p.id, e.currentTarget.checked)}
              />
              <span class="swatch" aria-hidden="true"></span>
              <div class="main">
                <div class="title">{p.title}</div>
                <div class="path mono muted" title={p.path}>{p.path}</div>
                {#if p.problem}<div class="problem">{p.problem}</div>{/if}
                {#if p.sharedWindowWith}
                  <div class="shared muted">
                    La sessione è in una scheda della finestra di {p.sharedWindowWith}.
                    <button class="inline" onclick={() => link(p)}>Collega un'altra finestra</button>
                  </div>
                {/if}
              </div>
              <span class="profile muted">{profileName(p.profileId)}</span>
              <span class="status" title={p.lastSessionId ? `Ultima sessione ${p.lastSessionId}` : undefined}>
                <span class="dot {p.status}"></span>
                {linking === p.id ? "Clicca la finestra da collegare…" : statusLabel[p.status]}
              </span>
              <div class="actions">
                <button
                  disabled={busy.has(p.id) || (!!p.problem && !p.windowOpen)}
                  onclick={() => primary(p)}
                >
                  {busy.has(p.id) ? "Avvio…" : p.windowOpen ? "Mostra" : "Avvia"}
                </button>
                <div class="menu-wrap">
                  <button class="ghost more" aria-label="Altre azioni per {p.title}" aria-haspopup="menu"
                    onclick={() => (menuFor = menuFor === p.id ? null : p.id)}>•••</button>
                  {#if menuFor === p.id}
                    <div class="menu right" role="menu">
                      <button role="menuitem" onclick={() => { menuFor = null; editing = p; }}>Modifica…</button>
                      <button role="menuitem" disabled={!p.windowOpen || !p.hasLayout}
                        onclick={() => { menuFor = null; run(p.id, p.title, () => api.reposition(p.id)); }}>Riposiziona finestra</button>
                      <button role="menuitem" onclick={() => link(p)}>Collega una finestra aperta…</button>
                      <button role="menuitem" disabled={!!p.problem} onclick={() => launch(p, true)}>Avvia nuova istanza</button>
                      <hr />
                      <button role="menuitem" class="danger" onclick={() => remove(p)}>Rimuovi dall'elenco</button>
                    </div>
                  {/if}
                </div>
              </div>
            </li>
          {/each}
          {#if dropIndex === app.projects.length && dragId}<li class="drop-line" aria-hidden="true"></li>{/if}
        </ul>
      {/if}
    {/if}
  {/if}

  {#if message}
    <div class="toast" class:error={message.error} role={message.error ? "alert" : "status"}>{message.text}</div>
  {/if}
</div>

{#if editing && app}
  <EditDialog project={editing} profiles={app.profiles} onclose={() => (editing = null)} />
{/if}
{#if importing && app}
  <ImportDialog
    mode={importing}
    profiles={app.profiles}
    defaultProfileId={app.settings.defaultProfileId}
    onclose={() => (importing = null)}
    ondone={(m) => { importing = null; say(m); }}
  />
{/if}

<style>
  .shell { height: 100vh; display: flex; flex-direction: column; position: relative; }
  .shell.drop::after {
    content: "Rilascia per aggiungere le cartelle";
    position: absolute; inset: 8px;
    display: grid; place-items: center;
    border: 2px dashed var(--working); border-radius: 12px;
    background: color-mix(in srgb, var(--working) 10%, transparent);
    font: 600 18px var(--font-display); color: var(--working);
    pointer-events: none;
  }
  .bar { display: flex; align-items: flex-end; justify-content: space-between; gap: 16px; padding: 16px 20px 10px; flex-wrap: wrap; }
  h1 { font: 600 24px/1.1 var(--font-display); margin: 0; letter-spacing: -0.01em; }
  .summary { margin: 4px 0 0; }
  .waiting-text { color: var(--waiting); font-weight: 600; }
  .tools { display: flex; gap: 6px; flex-wrap: wrap; align-items: center; }
  .notices { display: grid; gap: 6px; padding: 0 20px; }
  .notice { display: flex; align-items: center; gap: 12px; padding: 8px 12px; border-radius: var(--radius); background: var(--surface); border: 1px solid var(--line); }
  .notice > span { flex: 1; }
  .notice.warn { border-color: color-mix(in srgb, var(--waiting) 60%, var(--line)); background: color-mix(in srgb, var(--waiting) 8%, var(--surface)); }
  .bar-track { width: 160px; height: 6px; border-radius: 3px; background: var(--surface-2); overflow: hidden; }
  .bar-fill { height: 100%; background: var(--working); transition: width 0.3s ease; }

  .mapbox { height: 180px; margin: 10px 20px 4px; padding: 8px; border-radius: 10px; background: var(--surface-2); }

  .list { list-style: none; margin: 8px 0 0; padding: 0 12px 24px; overflow: auto; flex: 1; }
  .item {
    display: grid;
    grid-template-columns: 24px 20px 4px minmax(0, 1fr) 80px 250px auto;
    align-items: center;
    gap: 10px;
    padding: 7px 8px;
    border-radius: var(--radius);
    border-bottom: 1px solid var(--line);
  }
  .item:hover { background: var(--surface); }
  .item.disabled .main, .item.disabled .profile { opacity: 0.55; }
  .item.dragging { opacity: 0.5; }
  .item.flash { background: color-mix(in srgb, var(--working) 14%, var(--surface)); transition: background 0.6s; }
  .drop-line { height: 2px; background: var(--working); border-radius: 1px; margin: 0 8px; }
  .handle { cursor: grab; padding: 2px 4px; color: var(--muted); letter-spacing: -3px; touch-action: none; }
  .swatch { width: 4px; height: 30px; border-radius: 2px; background: var(--c); }
  .main { min-width: 0; }
  .title { font-weight: 600; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .path { white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .problem { color: var(--danger); font-size: 12px; }
  .shared { font-size: 12px; }
  .shared .inline {
    border: 0; background: none; padding: 0; font: inherit; color: var(--ink);
    text-decoration: underline; cursor: pointer;
  }
  .profile { font-size: 12.5px; }
  .status { display: flex; align-items: center; gap: 7px; font-size: 12.5px; white-space: nowrap; }
  .actions { display: flex; gap: 4px; justify-content: flex-end; }
  .more { letter-spacing: 1px; padding: 5px 8px; }

  .menu-wrap { position: relative; }
  .menu {
    position: absolute; top: calc(100% + 4px); z-index: 10;
    min-width: 230px; padding: 4px;
    display: grid;
    background: var(--surface); border: 1px solid var(--line); border-radius: 8px;
    box-shadow: 0 10px 30px rgb(0 0 0 / 0.18);
  }
  .menu.right { right: 0; }
  .menu button { border: 0; text-align: left; background: transparent; padding: 7px 10px; }
  .menu button:hover:not(:disabled) { background: var(--surface-2); }
  .menu hr { border: 0; border-top: 1px solid var(--line); margin: 4px 0; width: 100%; }

  .empty { padding: 48px 20px; max-width: 620px; }
  .empty h2 { font: 600 18px var(--font-display); margin: 0 0 6px; }
  .row { display: flex; gap: 8px; flex-wrap: wrap; margin-top: 14px; }

  .toast {
    position: absolute; left: 50%; bottom: 16px; transform: translateX(-50%);
    max-width: min(680px, 90vw);
    padding: 9px 14px; border-radius: 8px;
    background: var(--ink); color: var(--bg);
    box-shadow: 0 8px 24px rgb(0 0 0 / 0.25);
  }
  .toast.error { background: var(--danger); color: #fff; }

  @media (max-width: 900px) {
    .item { grid-template-columns: 24px 20px 4px minmax(0, 1fr) 150px auto; }
    .profile { display: none; }
  }
</style>
