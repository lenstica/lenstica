<script lang="ts">
  // A filled dot drawn where an icon goes, in the text colour: severities are
  // coloured dots rather than shapes. Takes an icon's props, so it fits
  // wherever a Lucide icon does (a row's tile, a filter option).
  import type { LucideProps } from "@lucide/svelte";

  let { size = 16, strokeWidth: _, absoluteStrokeWidth: __, color: ___, ...rest }: LucideProps = $props();
</script>

<svg width={size} height={size} viewBox="0 0 24 24" {...rest}><circle cx="12" cy="12" r="5.5" fill="currentColor" /></svg>
