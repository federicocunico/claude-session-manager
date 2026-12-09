<script lang="ts">
  import type { Monitor, Project } from "../lib/api";

  let { monitors, projects, onpick }: {
    monitors: Monitor[];
    projects: Project[];
    onpick: (p: Project) => void;
  } = $props();

  const PAD = 6;

  const bounds = $derived.by(() => {
    if (monitors.length === 0) return { x: 0, y: 0, w: 1, h: 1 };
    const l = Math.min(...monitors.map((m) => m.rect.left));
    const t = Math.min(...monitors.map((m) => m.rect.top));
    const r = Math.max(...monitors.map((m) => m.rect.right));
    const b = Math.max(...monitors.map((m) => m.rect.bottom));
    return { x: l, y: t, w: r - l, h: b - t };
  });

  // Text sizes in desktop pixels, proportional to the drawing so they stay legible.
  const fs = $derived(bounds.h * 0.075);
  const placed = $derived(projects.filter((p) => p.placement));
  const fallback = "var(--muted)";
</script>

{#if monitors.length > 0}
  <svg
    class="map"
    viewBox="{bounds.x - bounds.w * 0.01} {bounds.y - bounds.h * 0.02} {bounds.w * 1.02} {bounds.h * 1.04}"
    preserveAspectRatio="xMidYMid meet"
    role="img"
    aria-label="Posizione delle finestre sui monitor"
  >
    {#each monitors as m (m.id)}
      <g>
        <rect
          class="monitor"
          x={m.rect.left + PAD}
          y={m.rect.top + PAD}
          width={m.rect.right - m.rect.left - PAD * 2}
          height={m.rect.bottom - m.rect.top - PAD * 2}
          rx="28"
        />
        <text class="mlabel" x={m.rect.left + fs * 0.6} y={m.rect.bottom - fs * 0.6} font-size={fs}>
          {m.name} ({m.primary ? "principale, " : ""}{Math.round((m.dpi / 96) * 100)}%)
        </text>
      </g>
    {/each}
    {#each placed as p (p.id)}
      {@const r = p.placement!}
      <g
        class="win"
        class:open={p.windowOpen}
        role="button"
        tabindex="0"
        onclick={() => onpick(p)}
        onkeydown={(e) => (e.key === "Enter" || e.key === " ") && onpick(p)}
      >
        <title>{p.title}{p.windowOpen ? "" : " (posizione salvata)"}</title>
        <rect
          x={r.left}
          y={r.top}
          width={r.right - r.left}
          height={r.bottom - r.top}
          rx="14"
          style:--c={p.color ?? fallback}
        />
        <foreignObject x={r.left} y={r.top} width={r.right - r.left} height={Math.min(fs * 2.4, r.bottom - r.top)}>
          <div class="wlabel" style:--c={p.color ?? fallback} style:font-size="{fs}px">
            <span class="dot {p.status}"></span>{p.title}
          </div>
        </foreignObject>
      </g>
    {/each}
  </svg>
{/if}

<style>
  .map { width: 100%; height: 100%; display: block; }
  .monitor { fill: var(--surface); stroke: var(--line); stroke-width: 10; }
  .mlabel { fill: var(--muted); font-family: var(--font); }
  .win { cursor: pointer; }
  .win rect {
    fill: color-mix(in srgb, var(--c) 10%, transparent);
    stroke: var(--c);
    stroke-width: 9;
    stroke-dasharray: 34 22;
  }
  .win.open rect { fill: color-mix(in srgb, var(--c) 24%, var(--surface)); stroke-dasharray: none; }
  .win:hover rect, .win:focus-visible rect { stroke-width: 18; }
  .win:focus { outline: none; }
  .wlabel {
    line-height: 1.1;
    padding: 0.4em 0.6em;
    color: var(--ink);
    font-weight: 600;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    display: flex;
    align-items: center;
    gap: 0.35em;
  }
  .wlabel .dot { width: 0.6em; height: 0.6em; }
</style>
