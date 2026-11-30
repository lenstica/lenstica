<script lang="ts" module>
  import type { Settings } from "@lucide/svelte";

  /** One thing a page could not include, why, and what to do about it. */
  export type BlindSpot = {
    title: string;
    body?: string;
    /** Lines shown as they are, such as the sources that could not be read. */
    lines?: string[];
    /** What resolves it, as an icon button beside it (the label is its name
        and tooltip); `busy` while that is under way, spinning. */
    action?: { label: string; icon: typeof Settings; onclick: () => void; busy?: boolean };
  };
</script>

<script lang="ts">
  // What a page could not include (an app not running, a folder macOS keeps
  // from Lenstica), behind one button beside its main action instead of a
  // stack of notes above the list.
  import { Popover } from "bits-ui";
  import { ChevronDown, CircleDashed, LoaderCircle } from "@lucide/svelte";
  import { t } from "../i18n/index.svelte";
  import { popover } from "../styles";
  import IconButton from "./IconButton.svelte";

  let { spots }: { spots: BlindSpot[] } = $props();
</script>

{#if spots.length}
  <Popover.Root>
    <!-- Drawn like the lenses button beside it: "1 blind spot", then the arrow. -->
    <Popover.Trigger
      class="pill-text inline-flex h-control items-center gap-2 rounded-full border border-line bg-panel pl-3.5 pr-2.5 text-base font-medium shadow-card transition-colors hover:border-line-strong hover:bg-raised data-[state=open]:border-rim data-[state=open]:bg-glass-strong"
    >
      <CircleDashed size={14} aria-hidden="true" />{t("blindSpots.button", { count: spots.length })}<ChevronDown
        size={14}
        class="text-muted"
        aria-hidden="true"
      />
    </Popover.Trigger>
    <Popover.Portal>
      <Popover.Content
        side="bottom"
        align="end"
        sideOffset={6}
        aria-label={t("blindSpots.heading")}
        class="{popover} max-h-[calc(100vh-120px)] w-[min(420px,calc(100vw-32px))] overflow-auto"
      >
        <p class="m-0 border-b border-line px-4 py-2.5 text-xs font-semibold text-muted">{t("blindSpots.heading")}</p>
        <ul class="m-0 list-none p-0">
          {#each spots as spot (spot.title)}
            <li class="flex items-center gap-3 border-b border-line px-4 py-3 last:border-0">
              <div class="min-w-0 flex-1">
                <div class="text-sm font-semibold">{spot.title}</div>
                {#if spot.body}<p class="m-0 mt-0.5 text-sm text-muted">{spot.body}</p>{/if}
                {#if spot.lines?.length}
                  <ul class="m-0 mt-1 list-none p-0 font-mono text-xs text-muted">
                    {#each spot.lines as line (line)}<li class="break-words py-0.5">{line}</li>{/each}
                  </ul>
                {/if}
              </div>
              {#if spot.action}
                <IconButton
                  icon={spot.action.busy ? LoaderCircle : spot.action.icon}
                  label={spot.action.label}
                  disabled={spot.action.busy}
                  onclick={spot.action.onclick}
                  class="border border-line bg-panel text-fg shadow-card disabled:opacity-100 {spot.action.busy
                    ? '[&_svg]:animate-spin motion-reduce:[&_svg]:animate-none'
                    : ''}"
                />
              {/if}
            </li>
          {/each}
        </ul>
      </Popover.Content>
    </Popover.Portal>
  </Popover.Root>
{/if}
