<script lang="ts">
  // One permission an app holds: what it is, what it allows, who set it, and where to change it.
  import { Settings2, Shield, ShieldAlert } from "@lucide/svelte";
  import { post } from "../api";
  import { permissionAbout, permissionTitle } from "../assets";
  import { t } from "../i18n/index.svelte";
  import { model } from "../model.svelte";
  import type { Permission } from "../types";
  import IconButton from "./IconButton.svelte";

  let { permission: p }: { permission: Permission } = $props();
</script>

<div class="flex items-start gap-3 border-b border-line px-4 py-2.5 last:border-0">
  <span class="pt-0.5 {p.elevated ? 'text-t-high' : 'text-faint'}">
    {#if p.elevated}<ShieldAlert size={15} aria-hidden="true" />{:else}<Shield size={15} aria-hidden="true" />{/if}
  </span>
  <div class="min-w-0 flex-1">
    <div class="text-base font-medium">
      {permissionTitle(p)}{#if p.detail}<span class="font-normal text-muted"> · {p.detail}</span>{/if}
      {#if p.elevated}<span class="sr-only">, {t("assets.tags.elevated")}</span>{/if}
    </div>
    <div class="text-xs text-muted">{permissionAbout(p)}</div>
    {#if p.by === "organization" || p.by === "system"}<div class="mt-0.5 text-xs text-faint">{t(`assets.by.${p.by}`)}</div>{/if}
  </div>
  {#if p.settings && model.state?.platform === "macos"}
    <IconButton icon={Settings2} label={t("assets.changeInSettings")} onclick={() => post({ type: "openPermissionSettings", key: p.key })} />
  {/if}
</div>
