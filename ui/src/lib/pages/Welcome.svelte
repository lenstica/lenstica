<script lang="ts">
  // The first launch: what Lenstica may set, where it looks, and what it may
  // send. Nothing is set or checked until Start.
  import { Check, Plus } from "@lucide/svelte";
  import { start, welcomeOffer } from "../api";
  import Button from "../components/Button.svelte";
  import Callout from "../components/Callout.svelte";
  import Card from "../components/Card.svelte";
  import Chip from "../components/Chip.svelte";
  import FieldRow from "../components/FieldRow.svelte";
  import SectionHeading from "../components/SectionHeading.svelte";
  import Switch from "../components/Switch.svelte";
  import TextField from "../components/TextField.svelte";
  import { list, t, tOr } from "../i18n/index.svelte";
  import { model } from "../model.svelte";
  import { toast } from "../toasts.svelte";
  import type { Offer } from "../types";

  let offer = $state<Offer | null>(null);
  let managers = $state<string[]>([]);
  let folders = $state<string[]>([]);
  let lenses = $state<string[]>([]);
  let typed = $state("");
  /** Why what to offer could not be found out. */
  let problem = $state("");
  let starting = $state(false);

  const shown = $derived(model.state!.managers.filter((m) => offer?.managers.includes(m.id)));
  /** Those with a catch, until they are chosen: then the catch itself is shown. */
  const left = $derived(shown.filter((m) => m.byChoice && !managers.includes(m.id)));
  // None ticked: none is set, later ones included.
  const cooldownNote = $derived(
    t("welcome.cooldownNote", { days: model.state!.settings.min_days }) + (managers.length ? ` ${t("welcome.cooldownLater")}` : ""),
  );
  const toggled = (on: string[], item: string) => (on.includes(item) ? on.filter((i) => i !== item) : [...on, item]);

  async function look() {
    problem = "";
    try {
      const found = await welcomeOffer();
      offer = found;
      // Those whose cooldown has a catch are left for the person to choose.
      managers = model.state!.managers.filter((m) => found.managers.includes(m.id) && !m.byChoice).map((m) => m.id);
      folders = found.folders;
    } catch (e) {
      problem = String(e);
    }
  }
  look();

  function add(e: SubmitEvent) {
    e.preventDefault();
    addTyped();
  }

  function addTyped() {
    const folder = typed.trim();
    if (!folder || !offer) return;
    if (!offer.folders.includes(folder)) offer.folders.push(folder);
    if (!folders.includes(folder)) folders.push(folder);
    typed = "";
  }

  async function go() {
    // A folder typed but not added is meant too.
    addTyped();
    starting = true;
    try {
      await start({ offered: offer!.managers, managers, folders, lenses });
    } catch (e) {
      toast(String(e), false);
    } finally {
      starting = false;
    }
  }
</script>

<div class="relative h-full overflow-y-auto bg-bg">
  {#if model.state!.platform === "macos"}
    <div data-tauri-drag-region class="absolute inset-x-0 top-0 z-10 h-10"></div>
  {/if}
  <main class="mx-auto flex min-h-full max-w-[640px] flex-col justify-center px-8 py-12">
    <h1 class="m-0 text-[26px] font-semibold tracking-tight">{t("welcome.title")}</h1>
    <p class="mb-7 mt-1 text-base text-muted">{t("welcome.lead")}</p>

    {#if problem}
      <Callout tone="critical" class="flex items-center justify-between gap-3">
        <span>{problem}</span>
        <Button onclick={look}>{t("welcome.retry")}</Button>
      </Callout>
    {:else if !offer}
      <p class="text-sm text-muted" role="status">{t("welcome.looking")}</p>
    {:else}
      <SectionHeading title={t("welcome.cooldown")} note={cooldownNote} />
      <div class="flex flex-wrap gap-2">
        {#each shown as { id, name } (id)}
          <Chip selected={managers.includes(id)} onclick={() => (managers = toggled(managers, id))}>{@render tick(managers.includes(id))}{name}</Chip>
        {:else}
          <span class="text-sm text-muted">{t("welcome.noManagers")}</span>
        {/each}
      </div>
      {#if left.length}
        <p class="mb-0 mt-2 text-xs text-muted">{t("welcome.byChoice", { names: list(left.map((m) => m.name)) })}</p>
      {/if}
      {#each shown.filter((m) => m.byChoice && managers.includes(m.id)) as { id, name } (id)}
        <p class="mb-0 mt-2 text-xs text-muted">{name}: {tOr(`settings.catch.${id}`, "")}</p>
      {/each}

      <SectionHeading title={t("welcome.folders")} note={t("welcome.foldersNote")} class="mt-7" />
      <div class="flex flex-wrap gap-2">
        {#each offer.folders as folder (folder)}
          <Chip selected={folders.includes(folder)} onclick={() => (folders = toggled(folders, folder))}>{@render tick(folders.includes(folder))}<span class="max-w-[420px] truncate" title={folder}>{folder}</span></Chip>
        {/each}
        <form class="flex min-w-[240px] flex-1 gap-2" onsubmit={add}>
          <TextField bind:value={typed} placeholder={t("welcome.addFolder")} aria-label={t("welcome.addFolder")} class="min-w-0 flex-1" />
          <Button type="submit" disabled={!typed.trim()}>{t("welcome.add")}</Button>
        </form>
      </div>

      <SectionHeading title={t("welcome.checks")} note={t("welcome.checksNote")} class="mt-7" />
      <Card>
        {#each offer.lenses as id (id)}
          {@const label = tOr(`welcome.check.${id}`, id)}
          {@const note = tOr(`welcome.check.${id}Note`, "")}
          <FieldRow {label} {note}>
            <Switch checked={lenses.includes(id)} label="{label}. {note}" onchange={() => (lenses = toggled(lenses, id))} />
          </FieldRow>
        {/each}
      </Card>

      <p class="mb-0 mt-7 text-sm">{t("welcome.sends")}</p>
      <div class="mt-4"><Button variant="primary" disabled={starting} onclick={go}>{t("welcome.start")}</Button></div>
    {/if}
  </main>
</div>

{#snippet tick(on: boolean)}
  {#if on}<Check size={14} />{:else}<Plus size={14} class="text-faint" />{/if}
{/snippet}
