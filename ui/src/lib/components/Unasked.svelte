<script lang="ts">
  // Once, after an update: an earlier version set cooldowns without asking.
  // They stay, unless undone here or in Settings.
  import { post } from "../api";
  import { list, t } from "../i18n/index.svelte";
  import { model } from "../model.svelte";
  import { go } from "../router.svelte";
  import Button from "./Button.svelte";
  import Callout from "./Callout.svelte";

  const managers = $derived(model.state!.managers.filter((m) => model.state!.unasked.includes(m.id)));
  const risky = $derived(managers.filter((m) => m.byChoice));
  const names = (of: typeof managers) => list(of.map((m) => m.name));

  const told = () => post({ type: "told" });
  // What is undone leaves the list by itself, once it really is.
  const undo = () => post({ type: "undo", settings: risky.map((m) => m.id) });
  function review() {
    go("settings", "managers");
    told();
  }
</script>

{#if managers.length}
  <div class="mx-auto mt-5 max-w-page px-8">
    <Callout class="flex items-center justify-between gap-3">
      <span>
        {t("unasked.text", { names: names(managers) })}
        {#if risky.length}{t("unasked.catch", { names: names(risky) })}{/if}
      </span>
      <span class="flex shrink-0 gap-2">
        {#if risky.length}<Button variant="primary" onclick={undo}>{t("unasked.undo", { names: names(risky) })}</Button>{/if}
        <Button onclick={review}>{t("unasked.review")}</Button>
        <Button onclick={told}>{t("unasked.keep")}</Button>
      </span>
    </Callout>
  </div>
{/if}
