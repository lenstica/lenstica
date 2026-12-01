<script lang="ts">
  // The lenses behind a page, behind one pill: its state as a dot, how many
  // there are, and the lens cards when opened. Every page has one, so an
  // asset page's built-in lookup sits where a category's lenses do.
  import { Popover } from "bits-ui";
  import { ChevronDown } from "@lucide/svelte";
  import type { Snippet } from "svelte";
  import { t } from "../i18n/index.svelte";
  import type { LensState } from "../model.svelte";
  import { chevron, popover, popoverOffset, trigger } from "../styles";
  import StateDot from "./StateDot.svelte";

  type Props = { state: LensState; label: string; children: Snippet };
  let { state, label, children }: Props = $props();
</script>

<Popover.Root>
  <Popover.Trigger
    class={trigger}
  >
    <StateDot {state} />{label}<ChevronDown size={14} class={chevron} aria-hidden="true" />
  </Popover.Trigger>
  <Popover.Portal>
    <Popover.Content
      sideOffset={popoverOffset}
      align="end"
      class="{popover} z-50 flex max-h-[min(640px,80vh)] w-[min(460px,calc(100vw-32px))] flex-col gap-2 overflow-auto p-2"
      aria-label={t("category.lenses")}
    >
      {@render children()}
    </Popover.Content>
  </Popover.Portal>
</Popover.Root>
