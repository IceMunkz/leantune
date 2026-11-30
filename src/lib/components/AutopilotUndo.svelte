<script lang="ts">
  // "Undo Autopilot's changes": one button and a confirm dialog. Reverts every
  // tweak Autopilot applied and turns Autopilot off, so it doesn't redo them.
  import ConfirmDialog from "./ConfirmDialog.svelte";
  import { plural } from "../format";
  import { app, tweakName, undoAutopilot } from "../state.svelte";

  let { small = false }: { small?: boolean } = $props();

  let open = $state(false);
  let removeStartup = $state(true);
  let ids = $derived(app.autopilot?.undoable_ids ?? []);
  let enabled = $derived(app.settings?.autopilot ?? false);
  let startsWithWindows = $derived(app.settings?.start_with_windows ?? false);
</script>

{#if ids.length > 0}
  <button class="btn {small ? 'sm' : ''}" onclick={() => (open = true)}>
    Undo Autopilot's changes ({ids.length})
  </button>
{/if}

<ConfirmDialog
  bind:open
  title="Undo Autopilot's changes?"
  confirmLabel="Undo {plural(ids.length, 'change')}"
  danger
  width={520}
  onconfirm={() => undoAutopilot(startsWithWindows && removeStartup)}
>
  <div class="stack">
    <p>
      Puts back the original values for the {plural(ids.length, "setting")} Autopilot changed, using the backups it made before
      changing them.{enabled ? " Autopilot will be turned off, so it doesn't change them again." : ""}
    </p>
    <ul class="list small">
      {#each ids.slice(0, 8) as id (id)}<li>{tweakName(id)}</li>{/each}
      {#if ids.length > 8}<li class="muted">and {ids.length - 8} more</li>{/if}
    </ul>
    <p class="muted small">
      Temp files it cleaned up are gone for good and can't be restored. Some settings go back fully after a restart.
    </p>
    {#if startsWithWindows}
      <label class="check">
        <input type="checkbox" bind:checked={removeStartup} />
        <span>Also stop Leantune starting with Windows</span>
      </label>
    {/if}
  </div>
</ConfirmDialog>

<style>
  .list {
    margin: 0;
    padding-left: 18px;
    color: var(--text-2);
    columns: 2 200px;
  }
</style>
