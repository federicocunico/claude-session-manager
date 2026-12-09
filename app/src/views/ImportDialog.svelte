<script lang="ts">
  import Modal from "./Modal.svelte";
  import { api, errorText, type HistoryItem, type OpenSessionItem, type Profile } from "../lib/api";

  let { mode, profiles, defaultProfileId, onclose, ondone }: {
    mode: "open" | "history";
    profiles: Profile[];
    defaultProfileId: string | null;
    onclose: () => void;
    ondone: (msg: string) => void;
  } = $props();

  type Row = { key: string; path: string; profileId: string; sessionId?: string; registered: boolean; detail: string };

  const initialProfile = (() => defaultProfileId ?? profiles[0]?.id ?? "")();
  let profileId = $state(initialProfile);
  let rows = $state<Row[]>([]);
  let selected = $state<Set<string>>(new Set());
  let loading = $state(true);
  let error = $state<string | null>(null);

  const fmt = new Intl.DateTimeFormat("it-IT", { dateStyle: "medium", timeStyle: "short" });

  function fromOpen(items: OpenSessionItem[]): Row[] {
    return items.map((i) => ({
      key: `${i.profileId}|${i.path}`,
      path: i.path,
      profileId: i.profileId,
      sessionId: i.sessionId,
      registered: i.registered,
      detail: `profilo ${i.profileId}, sessione ${i.sessionId.slice(0, 8)}`,
    }));
  }

  function fromHistory(items: HistoryItem[], pid: string): Row[] {
    return items.map((i) => ({
      key: i.path,
      path: i.path,
      profileId: pid,
      registered: i.registered,
      detail: `usata il ${fmt.format(new Date(i.lastUsedMs))}, ${i.sessionCount} ${i.sessionCount === 1 ? "conversazione" : "conversazioni"}`,
    }));
  }

  async function load(pid: string) {
    loading = true;
    error = null;
    try {
      rows = mode === "open" ? fromOpen(await api.listOpenSessions()) : fromHistory(await api.listHistory(pid), pid);
      selected = new Set(mode === "open" ? rows.filter((r) => !r.registered).map((r) => r.key) : []);
    } catch (e) {
      error = errorText(e);
    } finally {
      loading = false;
    }
  }

  $effect(() => {
    load(profileId);
  });

  function toggle(key: string) {
    const s = new Set(selected);
    if (s.has(key)) s.delete(key);
    else s.add(key);
    selected = s;
  }

  async function confirm() {
    const items = rows
      .filter((r) => selected.has(r.key))
      .map((r) => ({ path: r.path, profileId: r.profileId, sessionId: r.sessionId }));
    try {
      const res = await api.importProjects(items);
      const parts = [`${res.added.length} ${res.added.length === 1 ? "progetto aggiunto" : "progetti aggiunti"}`];
      if (res.duplicates.length) parts.push(`${res.duplicates.length} già presenti`);
      if (res.errors.length) parts.push(res.errors.join("; "));
      ondone(parts.join(", "));
    } catch (e) {
      error = errorText(e);
    }
  }
</script>

<Modal title={mode === "open" ? "Importa le sessioni aperte" : "Importa dallo storico di Claude"} {onclose} wide>
  {#if mode === "history"}
    <label class="profile">
      Profilo
      <select bind:value={profileId}>
        {#each profiles as p (p.id)}<option value={p.id}>{p.name}</option>{/each}
      </select>
    </label>
  {:else}
    <p class="muted intro">Sessioni Claude in esecuzione adesso, per tutti i profili. Ogni progetto importato riprenderà la sua conversazione attuale.</p>
  {/if}

  {#if loading}
    <p class="muted">Lettura in corso…</p>
  {:else if error}
    <p class="error" role="alert">{error}</p>
  {:else if rows.length === 0}
    <p class="muted">{mode === "open" ? "Nessuna sessione Claude in esecuzione." : "Nessuna cartella nello storico di questo profilo."}</p>
  {:else}
    <ul class="list">
      {#each rows as r (r.key)}
        <li class:disabled={r.registered}>
          <label>
            <input type="checkbox" checked={selected.has(r.key)} disabled={r.registered} onchange={() => toggle(r.key)} />
            <span class="text">
              <span class="mono path">{r.path}</span>
              <span class="muted small">{r.registered ? "già registrato" : r.detail}</span>
            </span>
          </label>
        </li>
      {/each}
    </ul>
  {/if}

  {#snippet footer()}
    <span class="muted count">{selected.size} selezionati</span>
    <button onclick={onclose}>Annulla</button>
    <button class="primary" disabled={selected.size === 0} onclick={confirm}>Aggiungi {selected.size || ""}</button>
  {/snippet}
</Modal>

<style>
  .intro { margin: 0 0 10px; }
  .profile { display: flex; gap: 8px; align-items: center; margin-bottom: 10px; color: var(--muted); }
  .list { list-style: none; margin: 0; padding: 0; border: 1px solid var(--line); border-radius: var(--radius); }
  li + li { border-top: 1px solid var(--line); }
  li label { display: flex; gap: 10px; align-items: flex-start; padding: 8px 10px; cursor: pointer; }
  li.disabled label { cursor: default; opacity: 0.6; }
  .text { display: grid; gap: 2px; min-width: 0; }
  .path { overflow-wrap: anywhere; }
  .small { font-size: 12px; }
  .count { margin-right: auto; align-self: center; }
  .error { color: var(--danger); }
</style>
