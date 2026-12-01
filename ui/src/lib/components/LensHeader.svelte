<script lang="ts">
  // The top line of a lens's card: its state, its name and marks, and its
  // actions at the end.
  import type { Snippet } from "svelte";
  import type { LensState } from "../model.svelte";
  import StateDot from "./StateDot.svelte";

  type Props = { state: LensState; title: string; tags?: Snippet; actions: Snippet };
  let { state, title, tags, actions }: Props = $props();
</script>

<div class="flex items-center gap-2.5">
  <StateDot {state} />
  <h3 class="m-0 min-w-0 truncate text-base font-semibold">{title}</h3>
  {#if tags}{@render tags()}{/if}
  <span class="flex-1"></span>
  {@render actions()}
</div>
