<script lang="ts">
  // An asset running, paused or stopped, as a dot named for screen readers.
  import { t } from "../i18n/index.svelte";
  import type { Asset } from "../types";

  let { status }: { status: NonNullable<Asset["status"]> } = $props();

  const name = $derived(t(`assets.status.${status}`));
</script>

<span
  class="inline-block size-[8px] shrink-0 rounded-full {status === 'running' ? 'bg-clear' : status === 'paused' ? 'bg-medium' : 'border-[1.5px] border-faint'}"
  title={name}
  role="img"
  aria-label={name}
></span>
