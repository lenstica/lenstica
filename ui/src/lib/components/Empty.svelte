<script lang="ts">
  // What a list shows when it has nothing to show. `clear`: nothing because
  // all is well (checked, nothing needs attention), with the green dot.
  import type { Snippet } from "svelte";

  let { title, clear = false, children }: { title: string; clear?: boolean; children?: Snippet } = $props();
</script>

<div class="flex flex-col items-center justify-center gap-1.5 px-6 py-12 text-center" role={clear ? "status" : undefined}>
  <div class="flex items-center gap-2.5 text-md font-medium">
    {#if clear}<span class="size-[10px] shrink-0 rounded-full bg-clear" aria-hidden="true"></span>{/if}{title}
  </div>
  {#if children}<div class="max-w-md text-sm text-muted">{@render children()}</div>{/if}
</div>
