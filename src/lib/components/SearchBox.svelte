<script lang="ts">
  import { searchPlaces } from "$lib/api";
  import type { Place } from "$lib/types";

  interface Props {
    label: string;
    placeholder: string;
    onselect: (place: Place) => void;
  }
  let { label, placeholder, onselect }: Props = $props();

  let query = $state("");
  let results = $state<Place[] | null>(null);
  let searching = $state(false);
  let error = $state("");
  let latest = 0;

  // Searches on submit only: Nominatim does not allow search-as-you-type.
  async function search(event: SubmitEvent) {
    event.preventDefault();
    const text = query.trim();
    if (!text) return;
    const request = ++latest;
    searching = true;
    error = "";
    results = null;
    try {
      const found = await searchPlaces(text);
      if (request === latest) results = found;
    } catch (e) {
      if (request === latest) error = String(e);
    } finally {
      if (request === latest) searching = false;
    }
  }

  function reset() {
    latest++;
    results = null;
    error = "";
    searching = false;
  }

  function choose(place: Place) {
    reset();
    query = "";
    onselect(place);
  }
</script>

<form onsubmit={search}>
  <input
    type="search"
    aria-label={label}
    {placeholder}
    bind:value={query}
    oninput={reset}
    onkeydown={(e) => e.key === "Escape" && reset()}
  />
  <button type="submit" disabled={searching || !query.trim()}>
    {searching ? "Searching…" : "Search"}
  </button>
</form>

<div aria-live="polite">
  {#if error}
    <p class="error">{error}</p>
  {:else if results?.length === 0}
    <p class="muted">No places found. Try adding a city or postcode.</p>
  {/if}
</div>

{#if results?.length}
  <ul>
    {#each results as place, i (i)}
      <li>
        <button type="button" class="result" onclick={() => choose(place)}>
          <strong>{place.name}</strong>
          <span>{place.address}</span>
        </button>
      </li>
    {/each}
  </ul>
{/if}

<style>
  form {
    display: flex;
    gap: 8px;
  }
  input {
    flex: 1;
    min-width: 0;
  }
  p {
    margin: 8px 0 0;
  }
  ul {
    list-style: none;
    margin: 8px 0 0;
    padding: 0;
    border: 1px solid var(--border);
    border-radius: 6px;
    overflow: hidden;
  }
  li + li {
    border-top: 1px solid var(--border);
  }
  .result {
    display: block;
    width: 100%;
    border: 0;
    border-radius: 0;
    text-align: left;
  }
  .result span {
    display: block;
    font-size: 12px;
    font-weight: 400;
    color: var(--muted);
  }
</style>
