<script lang="ts">
  // A choice from a short list, one height (h-control).
  import { Select } from "bits-ui";
  import { Check, ChevronDown } from "@lucide/svelte";
  import { chevron, option, popover, popoverOffset, trigger } from "../styles";

  type Option = { value: string; label: string };
  type Props = { value: string; options: Option[]; onchange: (value: string) => void; label: string; disabled?: boolean; class?: string };
  let { value, options, onchange, label, disabled = false, class: cls = "" }: Props = $props();

  const shown = $derived(options.find((o) => o.value === value)?.label ?? value);
</script>

<!-- Controlled: it shows `value` as given, so a choice the app refuses goes back. -->
<Select.Root type="single" bind:value={() => value, (v) => v !== value && onchange(v)} items={options} {disabled}>
  <Select.Trigger aria-label={label} class="{trigger} min-w-28 justify-between {cls}">
    <span class="truncate">{shown}</span>
    <ChevronDown size={14} class={chevron} aria-hidden="true" />
  </Select.Trigger>
  <Select.Portal>
    <Select.Content sideOffset={popoverOffset} class="{popover} max-h-72 min-w-[var(--bits-select-anchor-width)] p-1.5">
      <Select.Viewport>
        {#each options as o (o.value)}
          <Select.Item value={o.value} label={o.label} class="{option} justify-between gap-4">
            {#snippet children({ selected })}
              {o.label}
              {#if selected}<Check size={14} />{/if}
            {/snippet}
          </Select.Item>
        {/each}
      </Select.Viewport>
    </Select.Content>
  </Select.Portal>
</Select.Root>
