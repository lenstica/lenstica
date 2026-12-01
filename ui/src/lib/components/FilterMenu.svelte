<script lang="ts" module>
  import type { Settings } from "@lucide/svelte";

  export type FilterOption<T extends string = string> = { value: T; label: string; count?: number; icon?: typeof Settings; tint?: string | null };
  /** One choice in the menu: where they come from, how severe. */
  export type FilterGroup<T extends string = string> = {
    heading: string;
    /** The option chosen; null for `all`. */
    value: T | null;
    /** The first option, which leaves everything in, when there is one. */
    all?: { label: string; count: number };
    options: FilterOption<T>[];
    // A method, so groups of different choices fit in one list.
    onchange(value: T | null): void;
  };
</script>

<script lang="ts">
  // The Filter button at the end of a search, and its menu: one choice per
  // group, each option with how many it leaves. The button names what it
  // filters by, highlighted, or just says Filter.
  import { DropdownMenu } from "bits-ui";
  import { Check, ChevronDown, ListFilter, X } from "@lucide/svelte";
  import { t } from "../i18n/index.svelte";
  import { chevron, option, popover, popoverOffset, trigger } from "../styles";
  import Eyebrow from "./Eyebrow.svelte";

  type Props = { groups: FilterGroup[]; active: string[]; onclear: () => void };
  let { groups, active, onclear }: Props = $props();

  // The menu's own values: an option's place in its group, or "all"; so an
  // option's value can be anything, an empty source too.
  const ALL = "all";
  const valueOf = (g: FilterGroup) => (g.value === null ? ALL : String(g.options.findIndex((o) => o.value === g.value)));
  const choose = (g: FilterGroup, v: string) => g.onchange(v === ALL ? null : g.options[Number(v)].value);
</script>

{#snippet item(value: string, o: Omit<FilterOption, "value">)}
  <DropdownMenu.RadioItem {value} class="{option} justify-between gap-3">
    {#snippet children({ checked })}
      <span class="flex min-w-0 items-center gap-2">
        {#if o.icon}
          <o.icon size={14} class="shrink-0 {o.tint ? '' : 'text-muted'}" style={o.tint ? `color: ${o.tint}` : undefined} aria-hidden="true" />
        {/if}
        <span class="truncate">{o.label}</span>
      </span>
      <span class="flex shrink-0 items-center gap-2">
        {#if o.count !== undefined}<span class="text-xs tabular text-faint">{o.count}</span>{/if}
        <span class="grid w-3.5 place-items-center">{#if checked}<Check size={14} aria-hidden="true" />{/if}</span>
      </span>
    {/snippet}
  </DropdownMenu.RadioItem>
{/snippet}

<DropdownMenu.Root>
  <DropdownMenu.Trigger class="{trigger} max-w-72" data-active={active.length > 0}>
    <ListFilter size={14} class="shrink-0" aria-hidden="true" />
    {#if active.length}<span class="sr-only">{t("filter.button")}:</span>{/if}
    <span class="truncate">{active.length ? active.join(" · ") : t("filter.button")}</span>
    <ChevronDown size={14} class={chevron} aria-hidden="true" />
  </DropdownMenu.Trigger>
  <DropdownMenu.Portal>
    <DropdownMenu.Content align="end" sideOffset={popoverOffset} class="{popover} max-h-[26rem] w-72 overflow-auto p-1.5">
      {#each groups as g, n (g.heading)}
        {#if n}<DropdownMenu.Separator class="my-1 h-px bg-line" />{/if}
        <DropdownMenu.RadioGroup value={valueOf(g)} onValueChange={(v) => choose(g, v)}>
          <DropdownMenu.GroupHeading class="px-2.5 pb-1 pt-1.5"><Eyebrow>{g.heading}</Eyebrow></DropdownMenu.GroupHeading>
          {#if g.all}{@render item(ALL, g.all)}{/if}
          {#each g.options as o, n (o.value)}{@render item(String(n), o)}{/each}
        </DropdownMenu.RadioGroup>
      {/each}
      {#if active.length}
        <DropdownMenu.Separator class="my-1 h-px bg-line" />
        <DropdownMenu.Item class={option} onSelect={onclear}>
          <X size={14} class="text-muted" aria-hidden="true" />{t("filter.clear")}
        </DropdownMenu.Item>
      {/if}
    </DropdownMenu.Content>
  </DropdownMenu.Portal>
</DropdownMenu.Root>
