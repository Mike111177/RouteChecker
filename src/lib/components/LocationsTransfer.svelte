<script lang="ts">
  import { tick } from "svelte";
  import { save } from "@tauri-apps/plugin-dialog";
  import { writeTextFile } from "@tauri-apps/plugin-fs";
  import {
    describe,
    ImportError,
    parseLocations,
    toJson,
    type Locations,
  } from "$lib/locations-file";

  interface Props {
    /** The locations as they are now */
    current: () => Locations;
    /** Replaces every location with the imported ones */
    onimport: (locations: Locations) => void;
  }
  let { current, onimport }: Props = $props();

  let message = $state("");
  let failed = $state(false);
  let fileInput: HTMLInputElement;
  let dialog: HTMLDialogElement;
  let cancelButton = $state<HTMLButtonElement>();
  /** A checked file waiting for the user to confirm the replacement */
  let pending = $state<{ data: Locations; file: string } | null>(null);

  const report = (text: string, error = false) => {
    message = text;
    failed = error;
  };

  async function exportLocations() {
    report("");
    const date = new Date().toISOString().slice(0, 10);
    try {
      const path = await save({
        defaultPath: `routechecker-locations-${date}.json`,
        filters: [{ name: "RouteChecker locations", extensions: ["json"] }],
      });
      if (!path) return;
      await writeTextFile(path, toJson(current()));
      report(`Exported ${describe(current())} to ${path.split(/[\\/]/).pop()}.`);
    } catch (e) {
      report(`Could not export: ${e}`, true);
    }
  }

  async function chooseFile() {
    const file = fileInput.files?.[0];
    // Cleared so that choosing the same file again still counts as a change.
    fileInput.value = "";
    if (!file) return;
    report("");
    let data: Locations;
    try {
      data = parseLocations(await file.text());
    } catch (e) {
      report(
        e instanceof ImportError ? `Could not import: ${e.message}` : `Could not read the file: ${e}`,
        true,
      );
      return;
    }
    const now = current();
    // Nothing to lose, so no need to ask.
    if (!now.starts.length && !now.destinations.length) {
      finish(data, file.name);
      return;
    }
    pending = { data, file: file.name };
    // Open only once the dialog's contents are drawn, then put the focus on
    // Cancel, so Enter or Esc never deletes anything.
    await tick();
    dialog.showModal();
    cancelButton?.focus();
  }

  function finish(data: Locations, file: string) {
    onimport(data);
    report(`Imported ${describe(data)} from ${file}.`);
  }

  function replace() {
    if (pending) finish(pending.data, pending.file);
    dialog.close();
  }
</script>

<span class="transfer">
  Locations:
  <button type="button" class="link" onclick={exportLocations}>Export</button>
  ·
  <button type="button" class="link" onclick={() => fileInput.click()}>Import</button>
  <input
    type="file"
    accept=".json,application/json"
    hidden
    bind:this={fileInput}
    onchange={chooseFile}
  />
</span>
{#if message}
  <span class:error={failed} role="status">{message}</span>
{/if}

<dialog
  bind:this={dialog}
  aria-labelledby="import-title"
  aria-describedby="import-warning"
  onclose={() => (pending = null)}
>
  {#if pending}
    <h3 id="import-title">Replace all your locations?</h3>
    <p id="import-warning">
      Importing <b>{pending.file}</b> will <strong>delete</strong> your current
      {describe(current())} and replace them with the {describe(pending.data)} in the file.
      This can't be undone.
    </p>
    <p class="hint">To keep a copy of what you have now, export it first.</p>
    <div class="actions">
      <button type="button" onclick={exportLocations}>Export current first</button>
      <span class="spacer"></span>
      <button type="button" bind:this={cancelButton} onclick={() => dialog.close()}
        >Cancel</button
      >
      <button type="button" class="danger" onclick={replace}>Delete and replace</button>
    </div>
    {#if message}<p class:error={failed} class="hint" role="status">{message}</p>{/if}
  {/if}
</dialog>

<style>
  .transfer {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 4px;
  }
  .link {
    padding: 0;
    border: 0;
    background: none;
    color: var(--accent);
    font-size: 12px;
    text-decoration: underline;
  }
  .link:hover {
    background: none;
  }
  .error {
    color: var(--danger);
  }
  dialog {
    max-width: 420px;
    padding: 18px 20px;
    border: 1px solid var(--border);
    border-radius: 10px;
    background: var(--bg);
    color: var(--text);
    box-shadow: 0 10px 40px rgb(0 0 0 / 45%);
    font-size: 14px;
  }
  dialog::backdrop {
    background: rgb(0 0 0 / 50%);
  }
  h3 {
    margin: 0 0 8px;
    font-size: 16px;
  }
  dialog p {
    margin: 0 0 10px;
    line-height: 1.45;
  }
  dialog strong {
    color: var(--danger);
  }
  .hint {
    color: var(--muted);
    font-size: 12px;
  }
  .actions {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-top: 14px;
  }
  .spacer {
    flex: 1;
  }
  .danger {
    border-color: var(--danger);
    background: var(--danger);
    color: var(--bg);
    font-weight: 600;
  }
  .danger:hover {
    filter: brightness(1.1);
    background: var(--danger) !important;
  }
</style>
