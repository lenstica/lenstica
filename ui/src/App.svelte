<script lang="ts">
  import { post } from "./lib/api";
  import { isKind } from "./lib/assets";
  import Button from "./lib/components/Button.svelte";
  import Callout from "./lib/components/Callout.svelte";
  import CodeBlock from "./lib/components/CodeBlock.svelte";
  import Empty from "./lib/components/Empty.svelte";
  import PromptDialog from "./lib/components/PromptDialog.svelte";
  import Toasts from "./lib/components/Toasts.svelte";
  import { i18n, t } from "./lib/i18n/index.svelte";
  import { model } from "./lib/model.svelte";
  import AssetPage from "./lib/pages/AssetPage.svelte";
  import CategoryPage from "./lib/pages/CategoryPage.svelte";
  import Overview from "./lib/pages/Overview.svelte";
  import Settings from "./lib/pages/Settings.svelte";
  import Sidebar from "./lib/pages/Sidebar.svelte";

  const category = $derived(model.state?.categories.find((c) => c.id === model.route.page));
  const kind = $derived(model.route.page === "assets" ? (isKind(model.route.sub) ? model.route.sub : "identities") : null);
  let main: HTMLElement | undefined = $state();

  // The language: the one picked in Settings, else the system's; the page says which.
  $effect(() => {
    i18n.choice = model.state?.settings.window?.language ?? "system";
    // A new list only when it changed: every state update brings a fresh copy.
    const system = model.state?.systemLanguages;
    if (system?.length && system.join() !== i18n.system.join()) i18n.system = system;
  });
  $effect(() => {
    document.documentElement.lang = i18n.locale;
  });

  // ⌘[ and ⌘] (Ctrl elsewhere) go back and forward, as in a browser.
  function keys(e: KeyboardEvent) {
    if (!(e.metaKey || e.ctrlKey) || e.altKey || e.shiftKey) return;
    if (e.key === "[") model.back();
    else if (e.key === "]") model.forward();
    else return;
    e.preventDefault();
  }

  // No web page menu (Reload, Inspect) on a right-click; a text field and
  // selected text keep theirs, for copy and paste.
  function menu(e: MouseEvent) {
    const field = (e.target as HTMLElement | null)?.closest("input, textarea, [contenteditable]");
    if (!field && !window.getSelection()?.toString()) e.preventDefault();
  }

  // A new page, a new section of Settings or a new kind of asset starts at the top.
  $effect(() => {
    if (model.route.page === "settings" || model.route.page === "assets") model.route.sub;
    else model.route.page;
    main?.scrollTo({ top: 0 });
  });
</script>

{#if model.loadError}
  <Empty title={t("app.loadError")}><CodeBlock text={model.loadError} class="text-left" /></Empty>
{:else if !model.state}
  <Empty title={t("app.loading")} />
{:else}
  <!-- The sidebar's colour fills the window and frames the page, which sits
       inset in a rounded panel with a thin border. -->
  <div class="relative flex h-full bg-sidebar">
    {#if model.state.platform === "macos"}
      <!-- The frame above the panel moves the window too. -->
      <div data-tauri-drag-region class="absolute inset-x-0 top-0 z-10 h-2"></div>
    {/if}
    <Sidebar />
    <div class="relative my-2 mr-2 flex min-w-0 flex-1 flex-col overflow-hidden rounded-lg border border-line bg-bg">
      {#if model.state.platform === "macos"}
        <!-- macOS has no title bar here: the top of the page moves the window (double-click zooms it). -->
        <div data-tauri-drag-region class="absolute inset-x-0 top-0 z-10 h-5"></div>
      {/if}
      <!-- Its scroll bar keeps clear of the panel's rounded corners (app.css). -->
      <main bind:this={main} class="min-h-0 min-w-0 flex-1 overflow-x-hidden overflow-y-scroll">
        {#if model.state.configError}
          <div class="mx-auto mt-5 max-w-page px-8">
            <Callout tone="attention" class="flex items-center justify-between gap-3">
              <span>{t("app.configError", { error: model.state.configError })}</span>
              <Button onclick={() => post({ type: "openConfig" })}>{t("app.openConfig")}</Button>
            </Callout>
          </div>
        {/if}
        {#if model.route.page === "settings"}
          <Settings />
        {:else if kind}
          {#key kind}<AssetPage {kind} />{/key}
        {:else if category}
          {#key category.id}<CategoryPage {category} />{/key}
        {:else}
          <Overview />
        {/if}
      </main>
    </div>
  </div>
{/if}
<PromptDialog />
<Toasts />
<svelte:window onkeydown={keys} oncontextmenu={menu} />
