<script lang="ts">
  // How many findings there are at each severity, most severe first, leaving
  // out the severities with none: "20 medium · 1 low".
  import { t } from "../i18n/index.svelte";
  import { SEVERITIES } from "../model.svelte";
  import type { Item } from "../types";
  import SeverityIcon from "./SeverityIcon.svelte";

  let { items }: { items: Item[] } = $props();
  const counts = $derived(
    SEVERITIES.toReversed()
      .map((severity) => ({ severity, count: items.filter((i) => i.severity === severity).length }))
      .filter((c) => c.count),
  );
</script>

<span class="flex flex-wrap gap-3">
  {#each counts as c (c.severity)}
    <span class="inline-flex items-center gap-1.5 text-sm text-muted">
      <SeverityIcon severity={c.severity} size={13} />
      <span><b class="tabular font-semibold text-fg">{c.count}</b> {t(`severity.${c.severity}`).toLowerCase()}</span>
    </span>
  {/each}
</span>
