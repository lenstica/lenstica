<script lang="ts">
  // Every text button, one height (h-control): primary for a page's main
  // action, secondary for the rest, quiet inside cards and rows. `busy`: its
  // icon spins while what it does is under way.
  import type { Snippet } from "svelte";
  import type { HTMLButtonAttributes } from "svelte/elements";

  type Props = HTMLButtonAttributes & { variant?: "primary" | "secondary" | "quiet"; busy?: boolean; ref?: HTMLButtonElement; children: Snippet };
  let { variant = "secondary", busy = false, ref = $bindable(), class: cls = "", children, ...rest }: Props = $props();

  const variants = {
    primary: "bg-primary text-on-primary shadow-card enabled:hover:opacity-90",
    secondary: "border border-line bg-panel text-fg shadow-card enabled:hover:border-line-strong enabled:hover:bg-raised",
    quiet: "text-muted enabled:hover:bg-glass enabled:hover:text-fg",
  };
</script>

<button
  bind:this={ref}
  type="button"
  class="pill-text inline-flex h-control shrink-0 items-center justify-center gap-1.5 whitespace-nowrap rounded-full px-3.5 text-base font-medium transition-[color,background-color,border-color,opacity] disabled:opacity-45 [&_svg]:shrink-0 {variants[variant]} {busy ? '[&_svg]:animate-spin motion-reduce:[&_svg]:animate-none' : ''} {cls}"
  {...rest}
>
  {@render children()}
</button>
