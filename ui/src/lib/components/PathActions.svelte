<script lang="ts">
  // What can be done with a file or folder: copy its path, and, each button
  // named for the app that does it, open it in the editor, show it in the file manager, open a
  // terminal in its folder. The apps are picked in Settings → General. Small
  // icons right after the path, shown while the pointer is on its line (or
  // one has focus); each names its app in its tooltip.
  import { Copy, FilePen, FolderOpen, SquareTerminal } from "@lucide/svelte";
  import { post } from "../api";
  import { t } from "../i18n/index.svelte";
  import { appAction, type Role } from "../openers";
  import IconButton from "./IconButton.svelte";

  type Props = { path: string; edit?: boolean; terminal?: boolean };
  let { path, edit = true, terminal = true }: Props = $props();

  const icons = { editor: FilePen, files: FolderOpen, terminal: SquareTerminal };
  const roles = $derived((["editor", "files", "terminal"] as Role[]).filter((r) => (r === "editor" ? edit : r === "terminal" ? terminal : true)));
</script>

<IconButton small icon={Copy} label={t("open.copyPath")} onclick={() => post({ type: "copyText", text: path, toast: t("open.copiedPath") })} />
{#each roles as role (role)}
  <IconButton small icon={icons[role]} label={appAction(role)} onclick={() => post({ type: "open", path, with: role })} />
{/each}
