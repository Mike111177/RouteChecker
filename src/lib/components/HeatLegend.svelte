<script lang="ts">
  import { formatDuration } from "$lib/format";
  import { BAND_COLOURS, bandOf, MIN_OPACITY } from "$lib/heatmap";

  interface Props {
    modeName: string;
    /** Band edges from the heatmap, or null before it has values */
    breaks: number[] | null;
    /** Value under the pointer: a number, null off the grid or off-road, undefined if no pointer */
    hover: number | null | undefined;
    progress: { done: number; total: number } | null;
    outdated: boolean;
    excluded: string[];
    error: string;
    onupdate: () => void;
    onclose: () => void;
  }
  let { modeName, breaks, hover, progress, outdated, excluded, error, onupdate, onclose }: Props =
    $props();

  const short = (seconds: number) => formatDuration(seconds).replace(" min", "m").replace(" h", "h");
  const hoverBand = $derived(breaks && typeof hover === "number" ? bandOf(hover, breaks) : null);
</script>

<div class="legend" role="region" aria-label="Heatmap">
  <div class="head">
    <strong>Weekly travel from each spot</strong>
    <button type="button" class="close" aria-label="Hide heatmap" onclick={onclose}>×</button>
  </div>
  <span class="muted">
    {modeName}, to the places you set how often you visit. Covers the area around your
    starts and places.
  </span>

  {#if breaks}
    <div class="bands">
      {#each BAND_COLOURS as colour, k (colour)}
        <!-- The last band fades out, as the worst areas do on the map. -->
        <div
          class="band"
          class:current={hoverBand === k}
          style:background={k === BAND_COLOURS.length - 1
            ? `linear-gradient(to right, ${colour}, color-mix(in srgb, ${colour} ${MIN_OPACITY * 100}%, transparent))`
            : colour}
          title={k === BAND_COLOURS.length - 1
            ? `${formatDuration(breaks[k])} or more a week, fading the worse it gets`
            : `${formatDuration(breaks[k])} to ${formatDuration(breaks[k + 1])} a week`}
        ></div>
      {/each}
    </div>
    <div class="ticks">
      {#each [0, 2, 4, 6, 8] as k (k)}
        <span>{short(breaks[k])}{k === 8 ? "+" : ""}</span>
      {/each}
    </div>
    <div class="ends muted">
      <span>Least travel</span>
      <span>Worse fades out</span>
    </div>
    <div class="here" aria-live="polite">
      {#if hover}
        Here: <strong>{formatDuration(hover)}</strong>/week
      {:else if hover === null}
        <span class="muted">Here: no data</span>
      {:else}
        <span class="muted">Point at the map to read a value</span>
      {/if}
    </div>
  {/if}

  {#if progress}
    <div class="status" role="status">
      Calculating {Math.round((100 * progress.done) / Math.max(1, progress.total))}%
      <progress max={progress.total} value={progress.done}></progress>
    </div>
  {/if}
  {#if excluded.length}
    <span class="warning">No route from this area, not counted: {excluded.join(", ")}</span>
  {/if}
  {#if error}<span class="error">{error}</span>{/if}
  {#if outdated && !progress}
    <span class="muted">Out of date: your places or travel mode changed.</span>
  {/if}
  {#if !progress}
    <button type="button" onclick={onupdate}>Recalculate</button>
  {/if}
</div>

<style>
  .legend {
    display: grid;
    gap: 4px;
    width: 280px;
    padding: 10px 12px;
    border: 1px solid var(--border);
    border-radius: 8px;
    background: var(--bg);
    box-shadow: 0 2px 8px rgb(0 0 0 / 20%);
    font-size: 12px;
  }
  .head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    font-size: 13px;
  }
  .close {
    padding: 0 4px;
    border: 0;
    background: none;
    font-size: 18px;
    line-height: 1;
    color: var(--muted);
  }
  .bands {
    display: grid;
    grid-template-columns: repeat(8, 1fr);
    gap: 2px;
    margin-top: 6px;
  }
  .band {
    height: 14px;
  }
  .band:first-child {
    border-radius: 3px 0 0 3px;
  }
  .band:last-child {
    border-radius: 0 3px 3px 0;
  }
  .band.current {
    outline: 2px solid var(--text);
    outline-offset: 1px;
  }
  .ticks,
  .ends {
    display: flex;
    justify-content: space-between;
    font-variant-numeric: tabular-nums;
  }
  .ends {
    font-size: 11px;
  }
  .here {
    font-variant-numeric: tabular-nums;
  }
  .status {
    display: grid;
    gap: 2px;
  }
  progress {
    width: 100%;
  }
  .warning {
    color: var(--warning);
  }
  button:not(.close) {
    justify-self: start;
    padding: 4px 10px;
  }
</style>
