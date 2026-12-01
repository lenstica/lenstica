<script lang="ts" generics="T extends { id: string }">
  // A list to pick from beside the details of the one picked (a category's
  // findings, a kind of asset): searched and filtered above the list, moved
  // through with the arrow keys, Home and End, and only the selected row in
  // the Tab order. The page draws the rows and the details.
  import { tick, type Snippet } from "svelte";
  import { Search } from "@lucide/svelte";
  import Card from "./Card.svelte";
  import Empty from "./Empty.svelte";
  import FilterMenu, { type FilterGroup } from "./FilterMenu.svelte";
  import TextField from "./TextField.svelte";

  type Props = {
    /** What the list shows, in the order drawn: the arrow keys follow it. */
    items: T[];
    /** The one picked; the first shown when none (or one no longer shown) is. */
    selected?: string | null;
    query?: string;
    search: { label: string; placeholder: string };
    filters: FilterGroup[];
    active: string[];
    onclear: () => void;
    listLabel: string;
    noMatch: { title: string; body: string };
    /** The grid's columns: how narrow the list may get differs by page. */
    columns: string;
    /** The rows, each telling whether it is `current` and calling `show` when clicked. */
    rows: Snippet<[current: T | null, show: (id: string) => void]>;
    detail: Snippet<[current: T]>;
    /** Picked, with a click, a key, or `show`. */
    onselect?: (item: T) => void;
  };
  let {
    items,
    selected = $bindable(null),
    query = $bindable(""),
    search,
    filters,
    active,
    onclear,
    listLabel,
    noMatch,
    columns,
    rows,
    detail,
    onselect,
  }: Props = $props();

  let list: HTMLDivElement | undefined = $state();
  const current = $derived(items.find((i) => i.id === selected) ?? items[0] ?? null);
  const selectedRow = () => list?.querySelector<HTMLElement>('[aria-selected="true"]');

  /** Pick a row and scroll it into view: to the nearest edge, or the middle. */
  export function show(id: string, block: ScrollLogicalPosition = "nearest") {
    selected = id;
    const item = items.find((i) => i.id === id);
    if (item) onselect?.(item);
    tick().then(() => selectedRow()?.scrollIntoView({ block }));
  }

  function keys(e: KeyboardEvent) {
    const at = items.findIndex((i) => i.id === current?.id);
    const to = e.key === "ArrowDown" ? at + 1 : e.key === "ArrowUp" ? at - 1 : e.key === "Home" ? 0 : e.key === "End" ? items.length - 1 : null;
    if (to === null || !items.length) return;
    e.preventDefault();
    show(items[Math.max(0, Math.min(items.length - 1, to))].id);
    tick().then(() => selectedRow()?.focus());
  }
</script>

<!-- The search and filters head the list; the details beside it are only as tall as they need. -->
<div class="grid min-h-[240px] flex-1 {columns} gap-3">
  <div class="flex min-h-0 flex-col">
    <div class="mb-3 flex gap-2">
      <TextField icon={Search} bind:value={query} type="search" aria-label={search.label} placeholder={search.placeholder} class="min-w-0 flex-1" />
      {#if filters.length}<FilterMenu groups={filters} {active} {onclear} />{/if}
    </div>
    {#if !items.length}
      <Card><Empty title={noMatch.title}>{noMatch.body}</Empty></Card>
    {:else}
      <!-- A container, so a row can show more where it has room. -->
      <div class="@container min-h-0 flex-1 overflow-auto pr-1.5">
        <div bind:this={list} role="listbox" aria-label={listLabel} tabindex="-1" onkeydown={keys} class="pb-1">
          {@render rows(current, show)}
        </div>
      </div>
    {/if}
  </div>
  {#if current}
    <Card class="max-h-full self-start overflow-y-auto overflow-x-hidden p-5" aria-live="polite">
      {@render detail(current)}
    </Card>
  {/if}
</div>
