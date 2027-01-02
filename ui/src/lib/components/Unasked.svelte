<script lang="ts">
  // Once, after an update: an earlier version set cooldowns without asking.
  // They stay, unless undone here or in Settings. Where it isn't certain that
  // Lenstica set one, undoing is left to its own row in Settings.
  import { post } from "../api";
  import { list, t } from "../i18n/index.svelte";
  import { model } from "../model.svelte";
  import { go } from "../router.svelte";
  import type { Change } from "../types";
  import Button from "./Button.svelte";
  import Callout from "./Callout.svelte";

  const all = $derived(model.state!.unasked);
  const unsure = $derived(all.filter((c) => c.unsure));
  const byChoice = (c: Change) => !!model.state!.managers.find((m) => m.id === c.setting)?.byChoice;
  const risky = $derived(all.filter(byChoice));
  const undoable = $derived(risky.filter((c) => !c.unsure));
  const names = (of: Change[]) => list(of.map((c) => c.name));

  /** What was asked is under way: until the state that follows, or a moment. */
  let busy = $state(false);
  $effect(() => {
    void all;
    busy = false;
  });
  function act(msg: Parameters<typeof post>[0]) {
    busy = true;
    setTimeout(() => (busy = false), 5000);
    post(msg);
  }

  // What is undone leaves the list by itself, once it really is.
  const undo = () => act({ type: "undo", settings: undoable.map((c) => c.setting) });
  function review() {
    go("settings", "managers");
    act({ type: "told" });
  }
</script>

{#if all.length}
  <div class="mx-auto mt-5 max-w-page px-8">
    <Callout class="flex flex-wrap items-center justify-between gap-3">
      <span class="min-w-[260px] flex-1">
        {t("unasked.text", { names: names(all) })}
        {#if risky.length}{t("unasked.catch", { names: names(risky) })}{/if}
        {#if unsure.length}{t("unasked.unsure", { names: names(unsure) })}{/if}
      </span>
      <span class="flex flex-wrap gap-2">
        {#if undoable.length}<Button variant="primary" disabled={busy} onclick={undo}>{t("unasked.undo", { names: names(undoable) })}</Button>{/if}
        <Button disabled={busy} onclick={review}>{t("unasked.review")}</Button>
        <Button disabled={busy} onclick={() => act({ type: "told" })}>{t("unasked.keep")}</Button>
      </span>
    </Callout>
  </div>
{/if}
