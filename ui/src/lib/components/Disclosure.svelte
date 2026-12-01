<script lang="ts">
  // More detail, folded away until asked for. The arrow turns as it opens, and
  // what's inside fades in (animate-reveal, app.css).
  import type { Snippet } from "svelte";
  import { ChevronRight } from "@lucide/svelte";

  let { summary, children }: { summary: string; children: Snippet } = $props();
</script>

<details class="group text-xs text-muted">
  <summary
    class="inline-flex cursor-default list-none select-none items-center gap-1 rounded-sm text-faint transition-colors hover:text-muted [&::-webkit-details-marker]:hidden"
  >
    <ChevronRight size={12} class="shrink-0 transition-transform duration-150 group-open:rotate-90 motion-reduce:transition-none" aria-hidden="true" />{summary}
  </summary>
  <div class="animate-reveal">{@render children()}</div>
</details>
