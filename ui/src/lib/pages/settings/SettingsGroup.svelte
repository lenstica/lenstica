<script lang="ts">
  // A group of settings: its heading and a card with a row per setting, each
  // with its control by its type.
  import { Check } from "@lucide/svelte";
  import Button from "../../components/Button.svelte";
  import Card from "../../components/Card.svelte";
  import FieldRow from "../../components/FieldRow.svelte";
  import SectionHeading from "../../components/SectionHeading.svelte";
  import Select from "../../components/Select.svelte";
  import Switch from "../../components/Switch.svelte";
  import Tag from "../../components/Tag.svelte";
  import TextArea from "../../components/TextArea.svelte";
  import TextField from "../../components/TextField.svelte";
  import { t } from "../../i18n/index.svelte";
  import { get, save, severityOptions } from "./common";
  import { GROUPS, type Group, type Setting } from "./groups";

  let { id }: { id: keyof typeof GROUPS } = $props();

  const group: Group = $derived(GROUPS[id]);

  /** A whole number within the setting's bounds; anything else puts back what was there. */
  function saveNumber(set: Extract<Setting, { type: "number" }>, input: HTMLInputElement, previous: unknown) {
    const n = input.value.trim() === "" ? NaN : Number(input.value);
    if (!Number.isInteger(n)) {
      input.value = String(previous ?? "");
      return;
    }
    const bounded = Math.min(set.max ?? Infinity, Math.max(set.min ?? -Infinity, n));
    input.value = String(bounded);
    save(set.path, bounded);
  }
</script>

<!-- One setting's control, by its type. -->
{#snippet control(set: Setting)}
  {@const label = t(set.label)}
  {#if set.type === "bool"}
    <Switch checked={!!get(set.path)} {label} onchange={(on) => save(set.path, on)} />
  {:else if set.type === "number"}
    {@const v = get(set.path)}
    <TextField
      type="number"
      value={v}
      min={set.min}
      max={set.max}
      aria-label={label}
      onchange={(e) => saveNumber(set, e.currentTarget, v)}
      class="w-24"
    />
  {:else if set.type === "select"}
    <Select {label} value={get(set.path)} options={severityOptions(set.options)} onchange={(value) => save(set.path, value)} />
  {:else}
    <TextArea
      mono
      value={(get(set.path) ?? []).join("\n")}
      aria-label={label}
      onchange={(e) => save(set.path, e.currentTarget.value.split("\n").map((x) => x.trim()).filter(Boolean))}
      class="min-h-16"
    />
  {/if}
{/snippet}

<SectionHeading level={3} title={t(group.title)} note={group.note ? t(group.note) : null} class="mt-7 first:mt-0" />
<Card>
  {#each group.settings as set (set.path.join("."))}
    {#snippet recommendation()}
      {#if set.type === "number" && set.recommended !== undefined}
        {@const recommended = set.recommended}
        {#if get(set.path) === recommended}
          <span title={set.why ? t(set.why) : undefined}><Tag><Check size={11} class="mr-1 text-t-clear" />{t("settings.recommended")}</Tag></span>
        {:else}
          <Button title={set.why ? t(set.why) : undefined} onclick={() => save(set.path, recommended)}>
            {t("settings.useRecommended", { value: recommended })}
          </Button>
        {/if}
      {/if}
    {/snippet}
    <FieldRow label={t(set.label)} note={set.why ? t(set.why) : null} extra={recommendation} stacked={set.type === "list"}>
      {@render control(set)}
    </FieldRow>
  {/each}
</Card>
