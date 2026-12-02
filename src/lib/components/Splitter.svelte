<script lang="ts">
  // A drag handle between two panes. Also works with arrow keys when focused.
  interface Props {
    /** "vertical" sits between side-by-side panes and drags left/right. */
    orientation: "vertical" | "horizontal";
    label: string;
    value: number;
    min: number;
    max: number;
    /** Called with the pointer or key movement in pixels, right or down positive. */
    onmove: (delta: number) => void;
  }
  let { orientation, label, value, min, max, onmove }: Props = $props();

  let last: number | null = null;
  const position = (e: PointerEvent) => (orientation === "vertical" ? e.clientX : e.clientY);

  function down(e: PointerEvent) {
    if (e.button !== 0) return;
    (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
    last = position(e);
    e.preventDefault();
  }

  function move(e: PointerEvent) {
    if (last === null) return;
    const now = position(e);
    onmove(now - last);
    last = now;
  }

  function up() {
    last = null;
  }

  function key(e: KeyboardEvent) {
    const step = e.shiftKey ? 64 : 16;
    const back = orientation === "vertical" ? "ArrowLeft" : "ArrowUp";
    const forward = orientation === "vertical" ? "ArrowRight" : "ArrowDown";
    if (e.key === back) onmove(-step);
    else if (e.key === forward) onmove(step);
    else return;
    e.preventDefault();
  }
</script>

<!-- A focusable separator with a value is the ARIA window splitter pattern,
     an interactive widget, which the linter does not recognise. -->
<!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
<div
  class="splitter {orientation}"
  role="separator"
  tabindex="0"
  aria-label={label}
  aria-orientation={orientation}
  aria-valuenow={Math.round(value)}
  aria-valuemin={min}
  aria-valuemax={max}
  onpointerdown={down}
  onpointermove={move}
  onpointerup={up}
  onpointercancel={up}
  onkeydown={key}
></div>

<style>
  .splitter {
    position: relative;
    z-index: 5;
    background: var(--border);
    touch-action: none;
  }
  /* A wider invisible grab area than the visible 1px line, across it only. */
  .splitter::before {
    content: "";
    position: absolute;
  }
  .vertical::before {
    inset: 0 -4px;
  }
  .horizontal::before {
    inset: -4px 0;
  }
  .vertical {
    width: 1px;
    cursor: col-resize;
  }
  .horizontal {
    height: 1px;
    cursor: row-resize;
  }
  .splitter:hover,
  .splitter:focus-visible,
  .splitter:active {
    background: var(--accent);
    outline: none;
  }
  .vertical:hover,
  .vertical:focus-visible,
  .vertical:active {
    box-shadow: 0 0 0 1px var(--accent);
  }
  .horizontal:hover,
  .horizontal:focus-visible,
  .horizontal:active {
    box-shadow: 0 0 0 1px var(--accent);
  }
</style>
