<script lang="ts">
  // The top of every page: its title (the page's only h1, with no icon: the
  // sidebar has those), a line of state, and its actions.
  import type { Snippet } from "svelte";

  type Props = { title: string; meta?: Snippet; actions?: Snippet };
  let { title, meta, actions }: Props = $props();
</script>

<header class="flex items-start gap-4">
  <div class="min-w-0 flex-1">
    <h1 class="m-0 text-2xl font-semibold tracking-tight">{title}</h1>
    {#if meta}<div class="mt-1.5 flex flex-wrap items-center gap-2 text-sm">{@render meta()}</div>{/if}
  </div>
  {#if actions}<div class="flex shrink-0 items-center gap-2">{@render actions()}</div>{/if}
</header>
