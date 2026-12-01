<script lang="ts">
  // Settings → AI agents: the skill and MCP server, and the prompt templates.
  import { Bot, ClipboardCopy } from "@lucide/svelte";
  import { post } from "../../api";
  import Button from "../../components/Button.svelte";
  import Card from "../../components/Card.svelte";
  import FieldRow from "../../components/FieldRow.svelte";
  import SectionHeading from "../../components/SectionHeading.svelte";
  import { t } from "../../i18n/index.svelte";
  import { model } from "../../model.svelte";
  import PromptTemplates from "./PromptTemplates.svelte";

  const agent = $derived(model.state!.agent);
</script>

<div>
  <SectionHeading level={3} title={t("settings.groups.agentTools")} note={t("settings.groups.agentToolsNote")} />
  <Card>
    <FieldRow
      label={t("settings.fields.skill")}
      note={agent.skillInstalled ? t("settings.fields.skillInstalled", { path: agent.skillPath }) : t("settings.fields.skillNotInstalled", { path: agent.skillPath })}
    >
      <Button onclick={() => post({ type: "installSkill" })}>
        <Bot size={14} />{agent.skillInstalled ? t("settings.fields.reinstall") : t("settings.fields.install")}
      </Button>
    </FieldRow>
    <FieldRow label={t("settings.fields.mcpClaude")} note={agent.mcpCommand}>
      <Button onclick={() => post({ type: "copyText", text: agent.mcpCommand })}><ClipboardCopy size={14} />{t("settings.fields.copyCommand")}</Button>
    </FieldRow>
    <FieldRow label={t("settings.fields.mcpOther")} note={t("settings.fields.mcpOtherNote")}>
      <Button onclick={() => post({ type: "copyText", text: agent.mcpJson })}><ClipboardCopy size={14} />{t("settings.fields.copyJson")}</Button>
    </FieldRow>
  </Card>
  <SectionHeading level={3} title={t("settings.groups.prompts")} note={t("settings.groups.promptsNote")} class="mt-7" />
  <PromptTemplates />
</div>
