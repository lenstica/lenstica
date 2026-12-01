<script lang="ts">
  // A path on a line of its own, shortened when long; the whole of it, and
  // what can be done with it (PathActions), while the pointer is on the line
  // or one of its buttons has focus.
  import { shortPath } from "../paths";
  import PathActions from "./PathActions.svelte";

  type Props = {
    /** The path as shown. */
    text: string;
    /** The other paths shown with it, for shortening it so it differs from each. */
    others?: string[];
    /** After it, as `:12` for a line in a file. */
    suffix?: string;
    /** The file or folder the buttons act on; no buttons without one. */
    path?: string;
    edit?: boolean;
    terminal?: boolean;
    as?: "div" | "li";
    class?: string;
  };
  let { text, others = [], suffix = "", path, edit, terminal, as = "div", class: cls = "" }: Props = $props();

  const short = $derived(shortPath(text, others));
</script>

<svelte:element this={as} class="group flex items-center gap-1.5 font-mono text-xs {cls}">
  <span class="min-w-0 truncate {short === text ? '' : 'group-hover:hidden'}" title={text}>{short}{suffix}</span>
  {#if short !== text}<span class="hidden min-w-0 break-all group-hover:inline">{text}{suffix}</span>{/if}
  {#if path}
    <span class="flex shrink-0 font-sans opacity-0 transition-opacity group-hover:opacity-100 focus-within:opacity-100">
      <PathActions {path} {edit} {terminal} />
    </span>
  {/if}
</svelte:element>
