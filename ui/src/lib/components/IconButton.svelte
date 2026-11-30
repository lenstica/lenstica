<script lang="ts">
  // A button that is only an icon: round, one height (h-control, or smaller
  // beside a line of text), named for screen readers and in its tooltip.
  import type { Settings } from "@lucide/svelte";
  import type { HTMLButtonAttributes } from "svelte/elements";

  type Props = HTMLButtonAttributes & { icon: typeof Settings; label: string; small?: boolean };
  let { icon: Icon, label, small = false, class: cls = "", ...rest }: Props = $props();
</script>

<button
  type="button"
  aria-label={label}
  title={label}
  class="grid {small ? 'size-6' : 'size-control'} shrink-0 place-items-center rounded-full text-muted transition-colors enabled:hover:bg-glass enabled:hover:text-fg disabled:opacity-35 {cls}"
  {...rest}
>
  <Icon size={small ? 14 : 17} />
</button>
