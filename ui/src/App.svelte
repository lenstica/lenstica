<script lang="ts">
  import { post } from "./lib/api";
  import { isKind } from "./lib/assets";
  import Button from "./lib/components/Button.svelte";
  import Callout from "./lib/components/Callout.svelte";
  import CodeBlock from "./lib/components/CodeBlock.svelte";
  import Empty from "./lib/components/Empty.svelte";
  import PromptDialog from "./lib/components/PromptDialog.svelte";
  import Toasts from "./lib/components/Toasts.svelte";
  import Unasked from "./lib/components/Unasked.svelte";
  import { i18n, t } from "./lib/i18n/index.svelte";
  import { model } from "./lib/model.svelte";
  import { back, forward, router } from "./lib/router.svelte";
  import AssetPage from "./lib/pages/AssetPage.svelte";
  import CategoryPage from "./lib/pages/CategoryPage.svelte";
  import Overview from "./lib/pages/Overview.svelte";
  import Settings from "./lib/pages/Settings.svelte";
  import Sidebar from "./lib/pages/Sidebar.svelte";
  import Welcome from "./lib/pages/Welcome.svelte";

  const category = $derived(model.state?.categories.find((c) => c.id === router.route.page));
  const kind = $derived(router.route.page === "assets" ? (isKind(router.route.sub) ? router.route.sub : "identities") : null);
  let main: HTMLElement | undefined = $state();

  // The page says which language it is in.
  $effect(() => {
    document.documentElement.lang = i18n.locale;
  });

  // ⌘[ and ⌘] (Ctrl elsewhere) go back and forward, as in a browser.
  function keys(e: KeyboardEvent) {
    if (!(e.metaKey || e.ctrlKey) || e.altKey || e.shiftKey) return;
    if (e.key === "[") back();
    else if (e.key === "]") forward();
    else return;
    e.preventDefault();
  }

  // No web page menu (Reload, Inspect) on a right-click; a text field and
  // selected text keep theirs, for copy and paste.
  function menu(e: MouseEvent) {
    const field = (e.target as HTMLElement | null)?.closest("input, textarea, [contenteditable]");
    if (!field && !window.getSelection()?.toString()) e.preventDefault();
  }

  // Every page shown starts at the top: a new one, a new section of Settings
  // or kind of asset, and the same one asked for again (each is a new route).
  $effect(() => {
    void router.route;
    main?.scrollTo({ top: 0 });
  });
</script>

{#if model.loadError}
  <Empty title={t("app.loadError")}><CodeBlock text={model.loadError} class="text-left" /></Empty>
{:else if !model.state}
  <Empty title={t("app.loading")} />
{:else if model.state.welcome}
  <Welcome />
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
        <Unasked />
        {#if router.route.page === "settings"}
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
