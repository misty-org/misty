import { useCliStatuses } from "@/features/engine-config/clis";
import { skillsHubAPI, type SkillRow } from "@/features/engine-config/skills";
import {
  Button,
  EmptyState,
  StoreCards,
  StoreList,
  StoreRow,
  StoreSection,
  useConfirmDelete,
} from "@misty/ui";
import { registryInstalls } from "@/native/registry";
import { useRegistryEngineIds, useRegistryEngines } from "./engine_catalog";
import { EngineCard } from "./ExploreEngines";
import { HearingCard } from "./ExploreSpeech";
import { useSpeech } from "./ExploreSpeechParts";
import { useInstallRecords, useSkillsHere } from "./explore_installs";
import { matching } from "./explore_index";
import { useExploreNav, useExploreQuery } from "./explore_view";
import { ListingLogo } from "./ListingRows";
import { MakerTile, pluginMaker } from "./PluginMaker";
import { useFoundEntries } from "./explore_updates";

const repoLink = (skill: SkillRow) =>
  skill.repoOwner && skill.repoName
    ? `https://github.com/${skill.repoOwner}/${skill.repoName}`
    : null;

export function SkillLogo({ skill }: { skill: SkillRow }) {
  return <MakerTile maker={pluginMaker({ link: repoLink(skill) })} name={skill.name} />;
}

export function NothingYet() {
  const skills = useSkillsHere();
  const records = useInstallRecords();
  if (skills.rows?.length || records.data?.some((one) => one.kind === "plugins")) return null;
  return (
    <EmptyState inline title="Nothing here yet" line="What you get in Explore shows up here." />
  );
}

const uninstallButton = (onClick: () => void) => (
  <Button size="sm" widthOf={["Uninstall"]} onClick={onClick}>
    Uninstall
  </Button>
);

function groupSkills(rows: SkillRow[]): SkillRow[][] {
  const groups = new Map<string, SkillRow[]>();
  for (const row of rows) {
    const key = `${row.name.toLowerCase()}\u0000${row.description}`;
    groups.set(key, [...(groups.get(key) ?? []), row]);
  }
  return [...groups.values()].sort((a, b) => a[0].name.localeCompare(b[0].name));
}

export function HeldSkills() {
  const nav = useExploreNav();
  const query = useExploreQuery();
  const skills = useSkillsHere();
  const { confirm, dialog } = useConfirmDelete();
  const groups = matching(groupSkills(skills.rows ?? []), query, (group) => [
    group[0].name,
    group[0].description,
    group[0].repoOwner,
  ]);
  const entries = useFoundEntries(
    "skills",
    (skills.rows ?? []).flatMap((row) => (row.registryId ? [row.registryId] : [])),
  );
  if (!groups.length) return null;
  const remove = (group: SkillRow[]) =>
    void confirm({
      title: `Uninstall ${group[0].name}?`,
      what: `${group[0].name} leaves every engine on this computer. You can get it again here.`,
      confirmLabel: "Uninstall",
      onConfirm: async () => {
        for (const row of group.filter((one) => !one.readonly))
          await skillsHubAPI.uninstall(row.id);
        await skills.reload();
      },
    });
  return (
    <StoreSection title="Skills" detail="On your engines">
      <StoreList label="Skills on your engines">
        {groups.map((group) => {
          const row = group[0];
          const entry = entries.find((one) => group.some((member) => member.registryId === one.id));
          return (
            <StoreRow
              key={`skill:${row.id}`}
              logo={entry ? <ListingLogo entry={entry} /> : <SkillLogo skill={row} />}
              title={row.name}
              line={row.description || undefined}
              maker={entry?.maker ?? row.repoOwner ?? undefined}
              action={
                group.every((one) => one.readonly)
                  ? undefined
                  : uninstallButton(() => remove(group))
              }
              onOpen={() =>
                nav.open(
                  entry
                    ? { kind: "skills", entry }
                    : { kind: "skill-here", ids: group.map((member) => member.id) },
                )
              }
            />
          );
        })}
      </StoreList>
      {dialog}
    </StoreSection>
  );
}

export function HeldPlugins() {
  const nav = useExploreNav();
  const query = useExploreQuery();
  const records = useInstallRecords();
  const { confirm, dialog } = useConfirmDelete();
  const held = matching(
    (records.data ?? []).filter((one) => one.kind === "plugins"),
    query,
    (one) => [one.name],
  );
  const entries = useFoundEntries(
    "plugins",
    held.map((one) => one.id),
  );
  if (!held.length) return null;
  const remove = (id: string, name: string) =>
    void confirm({
      title: `Uninstall ${name}?`,
      what: `${name} leaves every engine on this computer. You can get it again here.`,
      confirmLabel: "Uninstall",
      onConfirm: async () => {
        await registryInstalls.removePlugin(id);
        await records.reload();
      },
    });
  return (
    <StoreSection title="Plugins" detail="On your engines">
      <StoreList label="Plugins on your engines">
        {held.map((record) => {
          const entry = entries.find((one) => one.id === record.id);
          return (
            <StoreRow
              key={`plugin:${record.id}`}
              logo={
                entry ? (
                  <ListingLogo entry={entry} />
                ) : (
                  <MakerTile maker={pluginMaker({ link: null })} name={record.name} />
                )
              }
              title={record.name}
              line={entry?.description || undefined}
              maker={entry?.maker}
              action={uninstallButton(() => remove(record.id, record.name))}
              onOpen={entry ? () => nav.open({ kind: "plugins", entry }) : undefined}
            />
          );
        })}
      </StoreList>
      {dialog}
    </StoreSection>
  );
}

export function HeldEngines() {
  const engines = useRegistryEngines();
  const { statuses } = useCliStatuses(useRegistryEngineIds(), { probe: false });
  const query = useExploreQuery();
  const here = matching(
    engines.filter((engine) => statuses[engine.id]?.installed),
    query,
    (engine) => [engine.name, engine.maker],
  );
  if (!here.length) return null;
  return (
    <StoreSection title="Engines">
      <StoreCards label="Engines on this computer">
        {here.map((engine) => (
          <EngineCard key={engine.id} engine={engine} />
        ))}
      </StoreCards>
    </StoreSection>
  );
}

export function HeldSpeech() {
  const { catalog, settings } = useSpeech();
  const query = useExploreQuery();
  const held = matching(
    (catalog?.hearing ?? []).filter((model) => model.installed),
    query,
    (model) => [model.name, model.maker, model.description],
  );
  if (!held.length) return null;
  return (
    <StoreSection title="Speech">
      <StoreCards label="Speech on this computer">
        {held.map((model) => (
          <HearingCard key={model.id} model={model} current={settings.hearingModel} />
        ))}
      </StoreCards>
    </StoreSection>
  );
}
