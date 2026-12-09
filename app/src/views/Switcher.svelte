<script lang="ts">
  import { onMount, tick } from "svelte";
  import { listen } from "@tauri-apps/api/event";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { api, errorText, onStateChanged, statusLabel, type Project } from "../lib/api";

  let projects = $state<Project[]>([]);
  let query = $state("");
  let active = $state(0);
  let error = $state<string | null>(null);
  let input = $state<HTMLInputElement>();

  // Waiting sessions first, then open ones, then the rest in list order.
  const rank = (p: Project) => (p.status === "waiting" ? 0 : p.windowOpen || p.status !== "closed" ? 1 : 2);

  function score(p: Project, q: string): number | null {
    if (!q) return 0;
    const t = p.title.toLowerCase();
    const i = t.indexOf(q);
    if (i === 0) return 0;
    if (i > 0) return 1;
    // Subsequence match on title, then substring on path.
    let k = 0;
    for (const ch of t) if (ch === q[k]) k++;
    if (k === q.length) return 2;
    return p.path.toLowerCase().includes(q) ? 3 : null;
  }

  const results = $derived.by(() => {
    const q = query.trim().toLowerCase();
    return projects
      .map((p, i) => ({ p, i, s: score(p, q) }))
      .filter((x) => x.s !== null)
      .sort((a, b) => a.s! - b.s! || rank(a.p) - rank(b.p) || a.i - b.i)
      .map((x) => x.p);
  });

  $effect(() => {
    if (active >= results.length) active = Math.max(0, results.length - 1);
  });

  async function refresh() {
    try {
      projects = (await api.getState()).projects;
    } catch (e) {
      error = errorText(e);
    }
  }

  async function opened() {
    query = "";
    active = 0;
    error = null;
    await refresh();
    await tick();
    input?.focus();
  }

  async function choose(p: Project | undefined) {
    if (!p) return;
    try {
      await api.switchTo(p.id);
    } catch (e) {
      error = errorText(e);
      await getCurrentWindow().show();
    }
  }

  function onkey(e: KeyboardEvent) {
    if (e.key === "Escape") api.hideSwitcher();
    else if (e.key === "ArrowDown") active = Math.min(results.length - 1, active + 1);
    else if (e.key === "ArrowUp") active = Math.max(0, active - 1);
    else if (e.key === "Enter") choose(results[active]);
    else return;
    e.preventDefault();
  }

  onMount(() => {
    refresh();
    const un = [listen("switcher-shown", opened), onStateChanged(refresh)];
    const win = getCurrentWindow();
    const blur = win.onFocusChanged(({ payload }) => {
      if (!payload) api.hideSwitcher();
    });
    return () => [...un, blur].forEach((p) => p.then((f) => f()));
  });
</script>

<svelte:window onkeydown={onkey} />

<div class="palette">
  <input
    bind:this={input}
    bind:value={query}
    oninput={() => (active = 0)}
    placeholder="Vai alla sessione…"
    aria-label="Cerca un progetto"
    spellcheck="false"
  />
  <ul role="listbox" aria-label="Progetti">
    {#each results as p, i (p.id)}
      <li role="option" aria-selected={i === active}>
        <button class:active={i === active} onmousemove={() => (active = i)} onclick={() => choose(p)} tabindex="-1">
          <span class="dot {p.status}"></span>
          <span class="t">{p.title}</span>
          <span class="s muted">{p.windowOpen ? statusLabel[p.status] : p.status === "closed" ? "Invio per avviare" : statusLabel[p.status]}</span>
        </button>
      </li>
    {:else}
      <li class="none muted">{projects.length ? "Nessun progetto corrisponde" : "Nessun progetto registrato"}</li>
    {/each}
  </ul>
  {#if error}<p class="error" role="alert">{error}</p>{/if}
</div>

<style>
  :global(body) { background: transparent; }
  .palette {
    height: 100vh;
    display: flex;
    flex-direction: column;
    background: var(--surface);
    border: 1px solid var(--line);
    border-radius: 10px;
    overflow: hidden;
  }
  input {
    border: 0;
    border-bottom: 1px solid var(--line);
    border-radius: 0;
    padding: 14px 16px;
    font: 500 18px var(--font-display);
    background: transparent;
    outline: none;
  }
  ul { list-style: none; margin: 0; padding: 6px; overflow: auto; flex: 1; }
  li button {
    width: 100%;
    display: grid;
    grid-template-columns: 12px minmax(0, 1fr) auto;
    gap: 10px;
    align-items: center;
    border: 0;
    background: transparent;
    padding: 8px 10px;
    text-align: left;
    font-size: 14px;
  }
  li button.active { background: color-mix(in srgb, var(--working) 16%, var(--surface)); }
  .t { white-space: nowrap; overflow: hidden; text-overflow: ellipsis; font-weight: 500; }
  .s { font-size: 12px; }
  .none { padding: 14px 10px; }
  .error { color: var(--danger); margin: 0; padding: 8px 16px; border-top: 1px solid var(--line); }
</style>
