<script lang="ts">
  // The prompt for an AI agent, shown before it is copied: written by the
  // app with the user's templates, so what you read is exactly what is copied.
  import { Dialog } from "bits-ui";
  import { ClipboardCopy, Pencil, X } from "@lucide/svelte";
  import { post, promptText } from "../api";
  import { t } from "../i18n/index.svelte";
  import { model } from "../model.svelte";
  import { go } from "../router.svelte";
  import Button from "./Button.svelte";
  import Callout from "./Callout.svelte";
  import CodeBlock from "./CodeBlock.svelte";
  import IconButton from "./IconButton.svelte";

  type Prompt = Awaited<ReturnType<typeof promptText>>;

  // Written afresh for each prompt asked for; an answer for an earlier one is not shown.
  const answer = $derived(model.prompt && promptText(model.prompt.items));

  let copyButton: HTMLButtonElement | undefined = $state();
  // Ready to copy: Return copies. (While the prompt is being written the
  // button is disabled, and takes no focus.)
  $effect(() => copyButton?.focus());

  function copy({ text, count }: Prompt) {
    post({ type: "copyText", text, toast: count === 1 ? t("toast.copiedOne") : t("toast.copiedMany", { count }) });
    model.prompt = null;
  }

  function editTemplates() {
    model.prompt = null;
    go("settings", "agents");
  }

  function keys(e: KeyboardEvent) {
    // ⌘↩ copies, as the button says.
    if ((e.metaKey || e.ctrlKey) && e.key === "Enter") {
      e.preventDefault();
      copyButton?.click();
    }
  }
</script>

<!-- The prompt, or that it is being written, or why it could not be; and what can be done with it. -->
{#snippet content(prompt: Prompt | null, problem: string | null)}
  <div class="min-h-0 flex-1 overflow-auto px-5 py-4">
    {#if problem}
      <Callout tone="critical">{problem}</Callout>
    {:else if !prompt}
      <p class="m-0 text-sm text-muted" role="status">{t("prompt.writing")}</p>
    {:else}
      <CodeBlock text={prompt.text} class="p-4" />
    {/if}
  </div>

  <div class="flex items-center gap-2 border-t border-line px-5 py-3">
    <Button variant="quiet" onclick={editTemplates} title={t("prompt.editTitle")}><Pencil size={14} />{t("prompt.editTemplates")}</Button>
    {#if prompt?.text}
      <span class="text-xs text-faint">{t("prompt.findings", { count: prompt.count })} · {t("prompt.lines", { count: prompt.text.trimEnd().split("\n").length })}</span>
    {/if}
    <span class="flex-1"></span>
    <Button onclick={() => (model.prompt = null)}>{t("prompt.cancel")}</Button>
    <Button
      variant="primary"
      disabled={!prompt?.text}
      onclick={() => prompt && copy(prompt)}
      title={t("prompt.copyTitle")}
      bind:ref={copyButton}
    >
      <ClipboardCopy size={14} />{t("prompt.copy")}
    </Button>
  </div>
{/snippet}

<Dialog.Root open={!!model.prompt} onOpenChange={(open) => !open && (model.prompt = null)}>
  <Dialog.Portal>
    <Dialog.Overlay class="fixed inset-0 z-40 bg-scrim backdrop-blur-[2px] animate-fade" />
    <Dialog.Content
      onkeydown={keys}
      onOpenAutoFocus={(e) => e.preventDefault()}
      class="fixed left-1/2 top-1/2 z-50 flex max-h-[82vh] w-[min(760px,calc(100vw-48px))] -translate-x-1/2 -translate-y-1/2 flex-col rounded-xl border border-rim bg-panel shadow-card outline-none animate-pop"
    >
      <div class="flex items-start gap-3 border-b border-line px-5 py-4">
        <div class="min-w-0 flex-1">
          <Dialog.Title class="m-0 text-md font-semibold">{t("prompt.title")}</Dialog.Title>
          <Dialog.Description class="m-0 mt-0.5 truncate text-sm text-muted">{model.prompt?.about}</Dialog.Description>
        </div>
        <Dialog.Close>
          {#snippet child({ props })}<IconButton {...props} icon={X} label={t("prompt.close")} />{/snippet}
        </Dialog.Close>
      </div>

      {#await answer}
        {@render content(null, null)}
      {:then prompt}
        {@render content(prompt, null)}
      {:catch e}
        {@render content(null, String(e))}
      {/await}
    </Dialog.Content>
  </Dialog.Portal>
</Dialog.Root>
