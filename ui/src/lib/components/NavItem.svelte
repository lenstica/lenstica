<script lang="ts">
  // A navigation row (h-nav), a pill: the sidebar's pages, Settings' sections. Takes
  // the props of whatever it stands in for, such as a tab.
  import type { Snippet } from "svelte";
  import type { LucideIcon } from "@lucide/svelte";
  import type { HTMLButtonAttributes } from "svelte/elements";

  type Props = HTMLButtonAttributes & { icon: LucideIcon; label: string; active?: boolean; trailing?: Snippet };
  let { icon: Icon, label, active = false, trailing, ...rest }: Props = $props();
</script>

<button
  type="button"
  class="flex h-nav w-full shrink-0 items-center gap-[10px] rounded-full border px-[12px] text-left text-base transition-colors {active
    ? 'border-rim bg-selected font-medium text-fg'
    : 'border-transparent text-muted hover:bg-hover hover:text-fg'}"
  {...rest}
>
  <Icon size={17} strokeWidth={1.8} class="shrink-0" />
  <span class="min-w-0 flex-1 truncate">{label}</span>
  {#if trailing}{@render trailing()}{/if}
</button>
