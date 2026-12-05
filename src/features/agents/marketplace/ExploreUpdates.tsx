import { RefreshCw } from "lucide-react";
import { type ReactNode } from "react";
import {
  updateEnginesWhenIdle,
  useCliUpdateStates,
  versionText,
  type CliUpdateState,
  type CliVersionStatus,
} from "@/features/engine-config/clis";
import { useModelStore } from "@/features/models";
import { useSpeechModels } from "@/features/voice";
import {
  Button,
  ErrorState,
  notify,
  ProgressPill,
  StoreCard,
  StoreCards,
  StoreSection,
  StoreSkeleton,
  StoreTiles,
} from "@misty/ui";
import { type ListingEntry, type PluginEntry } from "@/native/registry";
import { type CatalogEngine } from "./engine_catalog";
import { AppItem, AppLogo } from "./ExploreApps";
import { EngineTile } from "./ExploreEngines";
import { pillProgress } from "./ExploreSpeechParts";
import { HeldModels, ModelLogo } from "./ExploreModels";
import { HeldTools, useHeldToolCount } from "./ExploreTools";
import { modelKind } from "./explore_models";
import type { ExploreCatalogApp } from "./explore_apps";
import { failureText, matching } from "./explore_index";
import { useReadyEngines } from "./explore_installs";
import { clearBackgroundUpdate, inBackground, useBackgroundUpdates } from "./background_updates";
import {
  asksMore,
  updateAppNow,
  updatePluginNow,
  updateSkillNow,
  updateSpeechNow,
} from "./update_actions";
import { useExploreNav, useExploreQuery } from "./explore_view";
import { askToRun, ListingLogo } from "./ListingRows";
import { MakerTile, pluginMaker } from "./PluginMaker";
import {
  HeldEngines,
  HeldPlugins,
  HeldSkills,
  HeldSpeech,
  NothingYet,
  SkillLogo,
} from "./ExploreHeld";
import {
  appProgress,
  useAppUpdates,
  useDownloads,
  useEngineUpdates,
  usePluginUpdates,
  useSkillUpdates,
  useSpeechUpdates,
  type SkillUpdate,
  type SpeechEntry,
} from "./explore_updates";

function engineLine(status: CliVersionStatus, update: CliUpdateState | undefined) {
  if (update?.updating) return "Updating";
  if (update?.waiting) return "Updates once its runs end";
  if (update?.error) return "Couldn't update";
  const from = status.localVersion ? versionText(status.localVersion) : "the version here";
  const to = status.latestVersion ? versionText(status.latestVersion) : "the latest";
  return `From ${from} to ${to}`;
}

export function InstalledPage({ spaceId }: { spaceId: string }) {
  const nav = useExploreNav();
  const query = useExploreQuery();
  const { apps, rows: allAppRows } = useAppUpdates(spaceId);
  const downloads = useDownloads(spaceId);
  const heldTools = useHeldToolCount();
  const skills = useSkillUpdates();
  const plugins = usePluginUpdates();
  const readyEngines = useReadyEngines();
  const engines = useEngineUpdates();
  const engineUpdates = useCliUpdateStates();
  const speech = useSpeechUpdates();
  const speechError = useSpeechModels((state) => state.error);
  const speechProgress = useSpeechModels((state) => state.progress);
  const models = useModelStore((state) => state.models);
  const modelsError = useModelStore((state) => state.error);
  const background = useBackgroundUpdates();
  const busy = (key: string) => background[key]?.updating === true;
  const lineFor = (key: string, line: string | undefined) => {
    const error = background[key]?.error;
    return error ? `Couldn't update: ${error}` : line;
  };

  const run = async (key: string, work: () => Promise<unknown>, done: string, failed: string) => {
    clearBackgroundUpdate(key);
    const outcome = await inBackground(key, work);
    if (!outcome) return;
    if (outcome.ok) {
      notify({ message: done });
      return;
    }
    const code = (outcome.reason as { code?: string }).code;
    notify({
      message:
        code === "conflict"
          ? `${failed}: it has changes of its own.`
          : failureText(outcome.reason, `${failed}.`),
      tone: "error",
    });
  };
  const updateApp = (app: ExploreCatalogApp) =>
    asksMore(apps, app)
      ? nav.open({ kind: "apps", id: app.id })
      : run(
          `app:${app.id}`,
          () => updateAppNow(apps, app),
          `${app.name} is up to date.`,
          `${app.name} couldn't be updated`,
        );
  const updateSkill = (skill: SkillUpdate) =>
    run(
      `skill:${skill.id}`,
      async () => {
        await updateSkillNow(skill);
        skills.reload();
      },
      `${skill.name} is up to date.`,
      `${skill.name} couldn't be updated`,
    );
  const updateEngine = (engine: CatalogEngine) => void updateEnginesWhenIdle([engine.id]);
  const updatePlugin = (entry: PluginEntry) =>
    run(
      `plugin:${entry.id}`,
      async () => {
        await updatePluginNow(entry, readyEngines, askToRun);
        plugins.reload();
      },
      `${entry.name} is up to date.`,
      `${entry.name} couldn't be updated`,
    );
  const updateSpeech = (entry: SpeechEntry) =>
    run(
      `speech:${entry.id}`,
      () => updateSpeechNow(entry),
      `${entry.name} is up to date.`,
      `${entry.name} couldn't be updated`,
    );

  const named = <T,>(items: readonly T[], name: (item: T) => (string | null | undefined)[]) =>
    matching(items, query, name);
  const appRows = named(allAppRows, ({ app }) => [app.name, app.maker]);
  const skillRows = named(skills.rows ?? [], (skill) => [skill.name, skill.description]);
  const pluginRows = named(plugins.rows, (entry) => [entry.name, entry.maker]);
  const engineRows = named(engines.rows, ({ engine }) => [engine.name, engine.maker]);
  const speechRows = named(speech ?? [], (entry) => [entry.name, entry.maker]);
  const count =
    appRows.length + skillRows.length + pluginRows.length + engineRows.length + speechRows.length;
  const updateAll = () => {
    for (const { app } of appRows) if (!asksMore(apps, app)) void updateApp(app);
    for (const skill of skillRows) void updateSkill(skill);
    for (const plugin of pluginRows) void updatePlugin(plugin);
    void updateEnginesWhenIdle(
      engineRows
        .filter(
          ({ engine }) => !engineUpdates[engine.id]?.updating && !engineUpdates[engine.id]?.waiting,
        )
        .map(({ engine }) => engine.id),
    );
    const packages = new Set<string>();
    for (const entry of speechRows) {
      if (packages.has(entry.packageKey)) continue;
      packages.add(entry.packageKey);
      void updateSpeech(entry);
    }
  };

  const loading =
    !apps.loaded ||
    skills.rows === null ||
    (speech === null && !speechError) ||
    (models === null && !modelsError) ||
    (!engines.settled && !engines.rows.length);
  if (apps.error && skills.error)
    return (
      <ErrorState
        inline
        title="Installed couldn't load"
        line={apps.error}
        action={{
          label: "Try again",
          icon: RefreshCw,
          variant: "secondary",
          onClick: () => {
            apps.reload();
            skills.reload();
          },
        }}
      />
    );
  if (loading && !apps.error && !skills.error)
    return (
      <>
        <StoreSkeleton label="Installed" look="cards" items={2} />
        <StoreSkeleton label="Installed" look="tiles" items={4} />
      </>
    );
  const downloading = new Set(downloads.apps.map((app) => app.id));
  const downloadingApps = named(downloads.apps, (app) => [app.name, app.maker]);
  const downloadingSpeech = named(downloads.speech, (entry) => [entry.name, entry.maker]);
  const downloadingModels = named(downloads.models, (model) => [model.name, model.maker]);
  const updating = new Set(allAppRows.map(({ app }) => app.id));
  const here = named(apps.listed, (app) => [app.name, app.maker]).filter(
    (app) =>
      apps.versionOf(app.id) !== undefined && !downloading.has(app.id) && !updating.has(app.id),
  );
  const updateButton = (
    key: string,
    onClick: () => void,
    progress?: { value?: number },
    name?: string,
  ): ReactNode =>
    progress || busy(key) ? (
      <ProgressPill
        value={progress?.value}
        label={`${progress ? "Downloading" : "Updating"}${name ? ` ${name}` : ""}`}
        size="sm"
        widthOf={["Update"]}
      />
    ) : (
      <Button variant="get" size="sm" widthOf={["Update"]} disabled={busy(key)} onClick={onClick}>
        Update
      </Button>
    );
  return (
    <>
      {downloadingApps.length || downloadingSpeech.length || downloadingModels.length ? (
        <StoreSection title="Downloading">
          <StoreCards label="Downloading">
            {downloadingApps.map((app) => (
              <StoreCard
                key={`app:${app.id}`}
                logo={<AppLogo app={app} size="item" />}
                title={app.name}
                line={apps.versionOf(app.id) === undefined ? "App" : `App, to ${app.version}`}
                action={
                  <ProgressPill
                    value={appProgress(apps.downloadOf(app.id))?.value}
                    label={`Downloading ${app.name}`}
                    size="sm"
                    widthOf={["Get", "Update"]}
                  />
                }
                onOpen={() => nav.open({ kind: "apps", id: app.id })}
              />
            ))}
            {downloadingSpeech.map((entry) => (
              <StoreCard
                key={`speech:${entry.id}`}
                logo={
                  <MakerTile
                    maker={pluginMaker({ author: entry.maker, link: entry.source })}
                    name={entry.name}
                  />
                }
                title={entry.name}
                line="Hearing model"
                action={
                  <ProgressPill
                    value={pillProgress(downloads.stateOf(entry).coming, true)?.value}
                    label={`Downloading ${entry.name}`}
                    size="sm"
                    widthOf={["Get", "Update"]}
                  />
                }
                onOpen={() => nav.open({ kind: "hearing", id: entry.id })}
              />
            ))}
            {downloadingModels.map((model) => (
              <StoreCard
                key={`model:${model.id}`}
                logo={<ModelLogo model={model} />}
                title={model.name}
                line={modelKind(model.group)}
                action={
                  <ProgressPill
                    value={pillProgress(downloads.modelStateOf(model).coming, true)?.value}
                    label={`Downloading ${model.name}`}
                    size="sm"
                    widthOf={["Get", "Update"]}
                  />
                }
                onOpen={() => nav.open({ kind: "model", id: model.id })}
              />
            ))}
          </StoreCards>
        </StoreSection>
      ) : null}
      {count ? (
        <StoreSection
          title="Updates"
          detail={`${count} ready`}
          action={
            count > 1 ? (
              <Button size="sm" onClick={updateAll}>
                Update all
              </Button>
            ) : undefined
          }
        >
          <StoreCards label="Updates">
            {appRows.map(({ app, from }) => (
              <StoreCard
                key={`app:${app.id}`}
                logo={<AppLogo app={app} size="item" />}
                title={app.name}
                line={lineFor(`app:${app.id}`, `From ${from} to ${app.version}`)}
                action={updateButton(
                  `app:${app.id}`,
                  () => void updateApp(app),
                  appProgress(apps.downloadOf(app.id)),
                  app.name,
                )}
                onOpen={() => nav.open({ kind: "apps", id: app.id })}
              />
            ))}
            {engineRows.map(({ engine, status }) => (
              <StoreCard
                key={`engine:${engine.id}`}
                logo={<EngineTile engine={engine} />}
                title={engine.name}
                line={engineLine(status, engineUpdates[engine.id])}
                state={engineUpdates[engine.id]?.updating ? "waiting" : undefined}
                action={
                  engineUpdates[engine.id]?.updating || engineUpdates[engine.id]?.waiting
                    ? null
                    : updateButton(
                        `engine:${engine.id}`,
                        () => void updateEngine(engine),
                        undefined,
                        engine.name,
                      )
                }
                onOpen={() => nav.open({ kind: "engines", id: engine.id })}
              />
            ))}
            {skillRows.map((skill) => (
              <StoreCard
                key={`skill:${skill.id}`}
                logo={<SkillLogo skill={skill} />}
                title={skill.name}
                line={lineFor(
                  `skill:${skill.id}`,
                  skill.repoOwner && skill.repoName
                    ? `From ${skill.repoOwner}/${skill.repoName}`
                    : skill.description,
                )}
                action={updateButton(
                  `skill:${skill.id}`,
                  () => void updateSkill(skill),
                  undefined,
                  skill.name,
                )}
                onOpen={
                  skill.entry
                    ? () => nav.open({ kind: "skills", entry: skill.entry as ListingEntry })
                    : undefined
                }
              />
            ))}
            {pluginRows.map((entry) => (
              <StoreCard
                key={`plugin:${entry.id}`}
                logo={<ListingLogo entry={entry} />}
                title={entry.name}
                line={lineFor(`plugin:${entry.id}`, "A newer version")}
                action={updateButton(
                  `plugin:${entry.id}`,
                  () => void updatePlugin(entry),
                  undefined,
                  entry.name,
                )}
                onOpen={() => nav.open({ kind: "plugins", entry })}
              />
            ))}
            {speechRows.map((entry) => (
              <StoreCard
                key={`speech:${entry.id}`}
                logo={
                  <MakerTile
                    maker={pluginMaker({ author: entry.maker, link: entry.source })}
                    name={entry.name}
                  />
                }
                title={entry.name}
                line={lineFor(`speech:${entry.id}`, "A newer version")}
                action={updateButton(
                  `speech:${entry.id}`,
                  () => void updateSpeech(entry),
                  pillProgress(speechProgress[entry.id] ?? speechProgress[entry.packageKey], false),
                  entry.name,
                )}
                onOpen={() => nav.open({ kind: "hearing", id: entry.id })}
              />
            ))}
          </StoreCards>
        </StoreSection>
      ) : null}
      {here.length ? (
        <StoreSection title="Apps" detail="On this computer">
          <StoreTiles label="Apps on this computer">
            {here.map((app) => (
              <AppItem key={app.id} apps={apps} app={app} />
            ))}
          </StoreTiles>
        </StoreSection>
      ) : null}
      <HeldSkills />
      <HeldPlugins />
      <HeldEngines />
      <HeldTools />
      <HeldSpeech />
      <HeldModels />
      {!query.trim() &&
      !count &&
      !downloads.apps.length &&
      !downloads.speech.length &&
      !downloads.models.length &&
      !heldTools &&
      !here.length ? (
        <NothingYet />
      ) : null}
    </>
  );
}
