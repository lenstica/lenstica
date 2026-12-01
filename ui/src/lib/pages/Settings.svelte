<script lang="ts">
  // Everything otherwise edited by hand, saved straight into the settings
  // file with its comments kept, in sections (`#settings/<section>`). Lenses
  // are turned on and off in their category.
  import { onMount, type Component } from "svelte";
  import { Tabs } from "bits-ui";
  import { FileText } from "@lucide/svelte";
  import { post } from "../api";
  import Button from "../components/Button.svelte";
  import NavItem from "../components/NavItem.svelte";
  import Page from "../components/Page.svelte";
  import PageHeader from "../components/PageHeader.svelte";
  import SectionHeading from "../components/SectionHeading.svelte";
  import { t } from "../i18n/index.svelte";
  import { repos } from "../repos.svelte";
  import { go, router } from "../router.svelte";
  import { sectionOf, sections, type SectionId } from "../sections";
  import About from "./settings/About.svelte";
  import Agents from "./settings/Agents.svelte";
  import Checks from "./settings/Checks.svelte";
  import General from "./settings/General.svelte";
  import Managers from "./settings/Managers.svelte";
  import Notifications from "./settings/Notifications.svelte";
  import Projects from "./settings/Projects.svelte";

  const SECTIONS: Record<SectionId, Component> = {
    general: General,
    notifications: Notifications,
    managers: Managers,
    projects: Projects,
    checks: Checks,
    agents: Agents,
    about: About,
  };

  // Repositories are looked for afresh each time Settings opens.
  onMount(() => repos.load());

  const section = $derived(sectionOf(router.route.sub));
  const Section = $derived(SECTIONS[section.id]);
</script>

<Page>
  <div class="max-w-[calc(210px+2rem+var(--container-form))]">
    {#snippet actions()}
      <Button onclick={() => post({ type: "openConfig" })}><FileText size={14} />{t("settings.editFile")}</Button>
    {/snippet}
    <PageHeader title={t("settings.title")} {actions} />

    <Tabs.Root
      value={section.id}
      onValueChange={(id) => go("settings", id)}
      orientation="vertical"
      class="mt-6 grid grid-cols-[210px_minmax(0,1fr)] items-start gap-8"
    >
      <Tabs.List aria-label={t("settings.sectionsLabel")} class="sticky top-6 flex flex-col gap-[2px]">
        {#each sections() as sec (sec.id)}
          <Tabs.Trigger value={sec.id}>
            {#snippet child({ props })}<NavItem {...props} icon={sec.icon} label={sec.title} active={section.id === sec.id} />{/snippet}
          </Tabs.Trigger>
        {/each}
      </Tabs.List>

      <Tabs.Content value={section.id} class="min-w-0 outline-none">
        <div>
          <SectionHeading size="lg" title={section.title} note={section.about} class="mb-1" />
          <div class="mt-5">
            <Section />
          </div>
        </div>
      </Tabs.Content>
    </Tabs.Root>
  </div>
</Page>
