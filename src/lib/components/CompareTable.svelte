<script lang="ts">
  import { formatDelta, formatDuration, formatShort, labelOf, letterOf } from "$lib/format";
  import { BAND_COLOURS } from "$lib/heatmap";
  import { isReady, type Score } from "$lib/score";
  import type { Destination, Period, Start, Times } from "$lib/types";

  interface Props {
    starts: Start[];
    destinations: Destination[];
    timesFor: (start: Start) => Times;
    scores: Record<string, Score>;
    activeStartId: string | null;
    bestStartId: string | null;
    /** When traffic is on: each place's departure, such as "Tue 8 AM", by id */
    departures: Record<string, string> | null;
    onselect: (id: string) => void;
  }
  let {
    starts,
    destinations,
    timesFor,
    scores,
    activeStartId,
    bestStartId,
    departures,
    onselect,
  }: Props = $props();

  const periodShort: Record<Period, string> = { week: "wk", month: "mo", year: "yr" };

  // Lowest weekly travel first; starts still loading or without a score last.
  const rows = $derived(
    starts
      .map((start, index) => ({ start, index, score: scores[start.id] }))
      .sort((a, b) => {
        const x = a.score && isReady(a.score) ? a.score.seconds : Infinity;
        const y = b.score && isReady(b.score) ? b.score.seconds : Infinity;
        return x === y ? a.index - b.index : x - y;
      }),
  );

  // Whether any time shown has traffic, from TomTom.
  const anyTraffic = $derived(rows.some((r) => r.score?.withTraffic));

  // Places that count towards the score first.
  const columns = $derived([
    ...destinations.filter((d) => d.visits?.count),
    ...destinations.filter((d) => !d.visits?.count),
  ]);

  /** Lowest and highest value in each column, across the starts that have one. */
  function rangeOf(values: (number | undefined)[]) {
    const known = values.filter((v): v is number => v !== undefined);
    return known.length > 1 ? { min: Math.min(...known), max: Math.max(...known) } : null;
  }
  const weeklyRange = $derived(
    rangeOf(rows.map((r) => (r.score && isReady(r.score) ? r.score.seconds : undefined))),
  );
  const columnRanges = $derived(
    Object.fromEntries(
      columns.map((d) => [
        d.id,
        rangeOf(starts.map((s) => timesFor(s)[d.id]?.durationS)),
      ]),
    ),
  );

  /** Same colours as the heatmap: green for the lowest in the column, red for the highest. */
  function shade(value: number | undefined, range: { min: number; max: number } | null) {
    if (value === undefined || !range || range.max === range.min) return null;
    const t = (value - range.min) / (range.max - range.min);
    const band = Math.min(BAND_COLOURS.length - 1, Math.floor(t * BAND_COLOURS.length));
    // Dark text clears 4.5:1 on every band but the red end, which takes white.
    const last = band === BAND_COLOURS.length - 1;
    return { background: BAND_COLOURS[band], color: last ? "#ffffff" : "#16202b" };
  }
</script>

<div class="wrap">
  <div class="sized">
  <table>
    <thead>
      <tr>
        <th scope="col" class="start">Start</th>
        <th scope="col" class="num weekly">Weekly travel</th>
        {#each columns as d (d.id)}
          <th scope="col" class="num" title={d.address || d.name}>
            {labelOf(d)}
            <span class="muted">
              {d.visits?.count ? `${d.visits.count}×/${periodShort[d.visits.per]}` : "not counted"}
              {#if departures?.[d.id]}· {departures[d.id]}{/if}
            </span>
          </th>
        {/each}
      </tr>
    </thead>
    <tbody>
      {#each rows as { start, index, score } (start.id)}
        {@const times = timesFor(start)}
        {@const weeklyShade = shade(
          score && isReady(score) ? score.seconds : undefined,
          weeklyRange,
        )}
        <tr
          class:active={start.id === activeStartId}
          onclick={() => onselect(start.id)}
        >
          <th scope="row" class="start">
            <button type="button" onclick={() => onselect(start.id)}>
              <span class="letter">{letterOf(index)}</span>
              {labelOf(start)}
            </button>
            {#if start.id === bestStartId}<span class="best">Lowest</span>{/if}
          </th>
          <td
            class="num weekly"
            class:shaded={weeklyShade}
            style:background={weeklyShade?.background}
            style:color={weeklyShade?.color}
          >
            {#if !score || score.waiting}
              <span class="muted">…</span>
            {:else if score.counted}
              <strong title={formatDuration(score.seconds)}>{formatShort(score.seconds)}</strong>
              {#if score.unreachable.length}
                <span class="muted" title={`No route to ${score.unreachable.join(", ")}`}>*</span>
              {/if}
              {#if score.withTraffic}
                <span
                  class="delta"
                  title={`Without traffic: ${formatDuration(score.noTrafficSeconds)}`}
                  >{formatDelta(score.seconds - score.noTrafficSeconds)}</span
                >
              {/if}
            {:else}
              <span class="muted">–</span>
            {/if}
          </td>
          {#each columns as d (d.id)}
            {@const commute = times[d.id]}
            {@const cellShade = shade(commute?.durationS, columnRanges[d.id])}
            <td
              class="num"
              class:faint={!d.visits?.count && !cellShade}
              class:shaded={cellShade}
              class:uncounted={!d.visits?.count}
              style:background={cellShade?.background}
              style:color={cellShade?.color}
            >
              {#if commute}
                {formatShort(commute.durationS)}
                {#if commute.noTrafficS !== undefined}
                  <span class="delta" title={`Without traffic: ${formatDuration(commute.noTrafficS)}`}
                    >{formatDelta(commute.durationS - commute.noTrafficS)}</span
                  >
                {/if}
              {:else if commute === null}
                <span class="muted">No route</span>
              {:else}
                <span class="muted">…</span>
              {/if}
            </td>
          {/each}
        </tr>
      {/each}
    </tbody>
  </table>
  <!-- A short legend under the table, wrapping at the table's width. -->
  <ul class="legend muted">
    {#if starts.length > 1}
      <li>
        Lowest
        <span class="key">
          {#each BAND_COLOURS as colour (colour)}<i style:background={colour}></i>{/each}
        </span>
        Highest, in each column
      </li>
    {/if}
    <li>One-way times · weekly travel is there and back</li>
    {#if anyTraffic}
      <li>
        <span class="source-tag">TomTom traffic</span>
        <b class="legend-delta">+N</b> is what traffic adds · hover a time for it without
      </li>
    {/if}
    {#if rows.some((r) => r.score?.unreachable.length)}
      <li>* Some places have no route and are not counted</li>
    {/if}
  </ul>
  </div>
</div>

<style>
  .wrap {
    height: 100%;
    overflow: auto;
    /* Lets the legend measure the visible width (100cqw). */
    container-type: inline-size;
  }
  /* Sized to its content, not stretched across the window, so columns stay close. */
  table {
    border-collapse: collapse;
    width: max-content;
    font-variant-numeric: tabular-nums;
  }
  th,
  td {
    padding: 3px 8px;
    border-bottom: 1px solid var(--border);
    text-align: left;
    white-space: nowrap;
    font-size: 13px;
  }
  /* Every time column the same width, wrapping long place names in the header. */
  th.num,
  td.num {
    width: 92px;
    min-width: 92px;
    max-width: 92px;
  }
  thead th.num {
    white-space: normal;
    overflow-wrap: anywhere;
    line-height: 1.25;
  }
  thead th.num span {
    white-space: nowrap;
  }
  th.start {
    max-width: 260px;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  thead th {
    position: sticky;
    top: 0;
    background: var(--bg);
    font-size: 12px;
    font-weight: 600;
    vertical-align: bottom;
  }
  thead th span {
    display: block;
    font-weight: 400;
  }
  .num {
    text-align: right;
  }
  .start {
    position: sticky;
    left: 0;
    background: var(--bg);
    z-index: 1;
  }
  thead .start {
    z-index: 2;
  }
  tbody tr {
    cursor: pointer;
  }
  tbody tr:hover > *,
  tr.active > * {
    background: var(--raised);
  }
  .start button {
    border: 0;
    padding: 0;
    background: none;
    font-weight: 600;
  }
  .letter {
    display: inline-grid;
    place-items: center;
    width: 20px;
    height: 20px;
    margin-right: 6px;
    border-radius: 5px;
    background: #5b6670;
    color: #fff;
    font-size: 11px;
  }
  tr.active .letter {
    background: #111;
  }
  .best {
    margin-left: 8px;
    padding: 1px 6px;
    border-radius: 4px;
    background: var(--text);
    color: var(--bg);
    font-size: 11px;
  }
  .faint {
    color: var(--muted);
  }
  /* A gap after the score column sets it apart from the per-place times. */
  th.weekly,
  td.weekly {
    border-right: 8px solid var(--bg);
  }
  /* Coloured cells keep their own text colour, including muted "No route" text. */
  td.shaded :global(.muted) {
    color: inherit;
  }
  /* Separates coloured cells, and keeps the row hover from hiding the colour. */
  td.shaded {
    box-shadow: inset 0 0 0 1px var(--bg);
  }
  td.uncounted.shaded {
    opacity: 0.6;
  }
  tbody tr:hover > td.shaded,
  tr.active > td.shaded {
    background-image: none;
  }
  /* Sized to the table, so the legend below wraps at the table's width. */
  .sized {
    display: inline-flex;
    flex-direction: column;
  }
  .legend {
    /* As wide as the table or the visible panel, whichever is narrower,
       without widening either, and staying in view when the table scrolls. */
    position: sticky;
    left: 0;
    width: 0;
    min-width: min(100%, 100cqw);
    display: flex;
    flex-wrap: wrap;
    gap: 4px 20px;
    margin: 0;
    padding: 6px 10px 8px;
    list-style: none;
    font-size: 11px;
  }
  .legend li {
    display: flex;
    align-items: center;
    gap: 6px;
    white-space: nowrap;
  }
  .key {
    display: inline-flex;
    gap: 1px;
  }
  .key i {
    width: 10px;
    height: 10px;
  }
  .key i:first-child {
    border-radius: 2px 0 0 2px;
  }
  .key i:last-child {
    border-radius: 0 2px 2px 0;
  }
  .legend-delta {
    color: var(--warning);
  }
  /* What traffic adds, beside the time, in the cell's text colour. */
  .delta {
    margin-left: 3px;
    font-size: 10px;
    font-weight: 600;
    opacity: 0.85;
  }
  td:not(.shaded) .delta {
    color: var(--warning);
  }
  .source-tag {
    padding: 0 5px;
    border: 1px solid var(--warning);
    border-radius: 4px;
    color: var(--warning);
    font-size: 11px;
    font-weight: 600;
    white-space: nowrap;
  }
</style>
