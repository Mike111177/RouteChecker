<script lang="ts">
  import { openUrl } from "@tauri-apps/plugin-opener";
  import { setTomtomKey } from "$lib/api";
  import { formatTime, type TomTomStatus } from "$lib/traffic";

  interface Props {
    status: TomTomStatus | null;
    /** "08:00" */
    time: string;
    /** The user's on/off switch, separate from having a key */
    enabled: boolean;
    onstatus: (status: TomTomStatus) => void;
    ontime: (time: string) => void;
    onenabled: (enabled: boolean) => void;
  }
  let { status, time, enabled, onstatus, ontime, onenabled }: Props = $props();

  let draft = $state("");
  let busy = $state(false);
  let error = $state("");

  async function save(event: SubmitEvent) {
    event.preventDefault();
    if (!draft.trim()) return;
    busy = true;
    error = "";
    try {
      onstatus(await setTomtomKey(draft));
      draft = "";
    } catch (e) {
      error = String(e);
    } finally {
      busy = false;
    }
  }

  async function remove() {
    busy = true;
    error = "";
    try {
      onstatus(await setTomtomKey(null));
    } catch (e) {
      error = String(e);
    } finally {
      busy = false;
    }
  }
</script>

<details class="traffic">
  <summary>
    Traffic: {status?.hasKey && enabled
      ? `on, from TomTom (default leave time Tue ${formatTime(time)})`
      : "off"}
  </summary>

  {#if status?.hasKey}
    <label class="switch">
      <input
        type="checkbox"
        checked={enabled}
        onchange={(e) => onenabled(e.currentTarget.checked)}
      />
      Use traffic for driving times
    </label>
  {/if}
  {#if status?.hasKey}
    {#if enabled}
    <p>
      Places without their own leave time use Tuesday at
      <input
        type="time"
        aria-label="Default leave time"
        value={time}
        onchange={(e) => e.currentTarget.value && ontime(e.currentTarget.value)}
      />. To set a place's own day and time, click the time next to it. The heatmap never uses
      traffic.
    </p>
    {/if}
    <p>
      TomTom requests this month: {status.usedThisMonth.toLocaleString()} of
      {status.limit.toLocaleString()}. The free plan allows
      {status.freeAllowance.toLocaleString()}, so at {status.limit.toLocaleString()} the app stops
      using traffic until next month.
    </p>
    <button type="button" class="small" disabled={busy} onclick={remove}>Remove key</button>
  {:else}
    <p>
      Add a free TomTom API key to include typical rush-hour traffic in driving times. The key
      is kept in your system's credential store.
      <button
        type="button"
        class="link"
        onclick={() => openUrl("https://developer.tomtom.com/")}>Get a key</button
      >
    </p>
    <form onsubmit={save}>
      <input
        type="password"
        autocomplete="off"
        spellcheck="false"
        placeholder="TomTom API key"
        aria-label="TomTom API key"
        bind:value={draft}
      />
      <button type="submit" class="small" disabled={busy || !draft.trim()}>
        {busy ? "Checking…" : "Save"}
      </button>
    </form>
  {/if}
  {#if error}<p class="error" role="alert">{error}</p>{/if}
</details>

<style>
  .switch {
    display: flex;
    align-items: center;
    gap: 6px;
    margin: 6px 0;
    color: var(--text);
  }
  .traffic summary {
    cursor: pointer;
    color: var(--text);
  }
  p {
    margin: 6px 0;
  }
  form {
    display: flex;
    gap: 6px;
  }
  form input {
    flex: 1;
    min-width: 0;
    padding: 3px 8px;
    font-size: 12px;
  }
  input[type="time"] {
    padding: 1px 4px;
    font-size: 12px;
  }
  .small {
    padding: 3px 10px;
    font-size: 12px;
  }
  .link {
    padding: 0;
    border: 0;
    background: none;
    color: var(--accent);
    font-size: 12px;
    text-decoration: underline;
  }
</style>
