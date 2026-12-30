import { useCallback, useEffect, useMemo, useState } from "react";
import { Mark, SettingsRow, SettingsSection, Switch, hasMark, notify } from "@misty/ui";
import { directAppsAPI, listenDirectApps } from "@/api/direct_apps";
import type { catalogRows } from "@/features/agents/skill_library";
import { OFFERED_ENGINES } from "@/features/engine-config/channels";
import { OFFICIAL_REMOTE_MCP_DIRECTORY } from "@/features/engine-config/mcp_directory";
import { engineLabel, useMcpInventory } from "@/features/engine-config/mcp_inventory";
import {
  loadExtensionHubState,
  saveExtensionInstall,
  type AddedExtensionRepo,
  type ExtensionBinding,
  type ExtensionHubState,
} from "@/features/extensions/github_repos";
import { useBotsStore, type StoredBotRecord } from "@/features/sessions";
import { errorText } from "@/shared/lib/format";
import { hubRoute, openHubSection } from "@/shared/lib/hub_route";
import { requestOpenRoute } from "@/shared/lib/open_route";
import { markForEngine, markForMcp } from "@/desktop/shell/DesktopLayout/hub/brand_helpers";
import { extensionsChanged, readLocalSkills } from "@/desktop/shell/DesktopLayout/hub/hub_sources";
import {
  BOT_SCOPE_ALL,
  isSkillAssignedToBot,
  managedSourceLabel,
  toggleBotInSkillScope,
  type ManagedSkillRecord,
} from "@/desktop/shell/DesktopLayout/hub/skill_management";
import { changeBot } from "./bot_cards";

type LoadedHubState = ExtensionHubState & {
  managedSkills?: ManagedSkillRecord[];
};

interface DirectAppSummary {
  id: string;
  name: string;
  url: string;
}

interface BotMcpItem {
  id: string;
  name: string;
  source: string;
  mark?: string;
  defaultEngines: string[];
  installedHere: boolean;
}

interface BotSkillItem {
  id: string;
  name: string;
  source: string;
  defaultEngines: string[];
}

function useHubExtensionsState() {
  const [repos, setRepos] = useState<AddedExtensionRepo[]>([]);
  const [installedIds, setInstalledIds] = useState<string[]>([]);
  const [bindings, setBindings] = useState<Record<string, ExtensionBinding>>({});
  const [managedSkills, setManagedSkills] = useState<ManagedSkillRecord[]>([]);

  const reload = useCallback(() => {
    void loadExtensionHubState()
      .then((loaded) => {
        const full = loaded as LoadedHubState;
        setRepos(full.repos);
        setInstalledIds(full.installedIds);
        setBindings(full.bindings);
        setManagedSkills(full.managedSkills ?? []);
      })
      .catch(() => {
        // Non-native or signed-out state starts empty.
      });
  }, []);

  useEffect(() => {
    reload();
    return extensionsChanged.listen(reload);
  }, [reload]);

  return { repos, installedIds, bindings, setBindings, managedSkills, reload };
}

/** MCP services this Bot is allowed to call (requires signed Bot card + Hub binding). */
export function BotServicesSection({ bot }: { bot: StoredBotRecord }) {
  const { repos, installedIds, bindings, setBindings } = useHubExtensionsState();
  const { inventory, reload: reloadInventory } = useMcpInventory(null);
  const [connections, setConnections] = useState<DirectAppSummary[]>([]);
  const [busyId, setBusyId] = useState<string | null>(null);

  const reloadConnections = useCallback(() => {
    void directAppsAPI
      .list()
      .then((list) =>
        setConnections(list.map((app) => ({ id: app.id, name: app.name, url: app.url }))),
      )
      .catch(() => undefined);
  }, []);

  useEffect(() => {
    reloadConnections();
    const stopDirect = listenDirectApps(() => reloadConnections());
    const stopHub = extensionsChanged.listen(() => {
      void reloadInventory();
      reloadConnections();
    });
    return () => {
      stopHub();
      void stopDirect.then((unlisten) => unlisten());
    };
  }, [reloadConnections, reloadInventory]);

  const cardAllowed = useMemo(
    () => new Set(bot.card.allowed_mcp_servers ?? []),
    [bot.card.allowed_mcp_servers],
  );

  const services = useMemo<BotMcpItem[]>(() => {
    const map = new Map<string, BotMcpItem>();

    for (const entry of (inventory?.engines ?? []).flatMap((engine) => engine.config.entries)) {
      const id = `local-mcp:${entry.id}`;
      map.set(id, {
        id,
        name: entry.name,
        source: [engineLabel[entry.engine], entry.transport].filter(Boolean).join(", "),
        mark: markForEngine(entry.engine),
        defaultEngines: [entry.engine],
        installedHere: true,
      });
    }

    for (const conn of connections) {
      const dir = OFFICIAL_REMOTE_MCP_DIRECTORY.find((entry) => entry.url === conn.url);
      const id = dir ? `remote:${dir.id}` : `direct:${conn.id}`;
      if (!map.has(id)) {
        map.set(id, {
          id,
          name: dir?.name ?? conn.name,
          source: dir ? `${dir.publisher}, remote` : "Connected app",
          mark: dir ? markForMcp(dir.id) : markForMcp(conn.name),
          defaultEngines: [...OFFERED_ENGINES],
          installedHere: true,
        });
      }
    }

    for (const repo of repos) {
      if (repo.security.verdict === "blocked") continue;
      for (const ext of repo.extensions) {
        if (ext.kind !== "mcp") continue;
        const transport = ext.transport;
        const remoteUrl = transport && transport.type !== "stdio" ? transport.url : undefined;
        const connected = Boolean(remoteUrl) && connections.some((app) => app.url === remoteUrl);
        if (!connected && !installedIds.includes(ext.id)) continue;
        if (!map.has(ext.id)) {
          map.set(ext.id, {
            id: ext.id,
            name: ext.name,
            source: `${repo.owner}/${repo.repo}`,
            mark: markForMcp(ext.name),
            defaultEngines: [...OFFERED_ENGINES],
            installedHere: true,
          });
        }
      }
    }

    // Also surface any MCP service authorized on the Bot's signed card from another computer
    // so the owner can always see and revoke it.
    for (const allowedId of cardAllowed) {
      if (!map.has(allowedId)) {
        map.set(allowedId, {
          id: allowedId,
          name: allowedId.replace(/^(local-mcp|remote|direct):/, ""),
          source: "Authorized on this Bot’s card",
          defaultEngines: [...OFFERED_ENGINES],
          installedHere: false,
        });
      }
    }

    return [...map.values()].sort((a, b) => a.name.localeCompare(b.name));
  }, [cardAllowed, connections, installedIds, inventory, repos]);

  const toggleService = async (service: BotMcpItem, enabled: boolean) => {
    setBusyId(service.id);
    try {
      const currentAllowed = bot.card.allowed_mcp_servers ?? [];
      const inCard = currentAllowed.includes(service.id);
      if (inCard !== enabled) {
        const nextAllowed = enabled
          ? [...new Set([...currentAllowed, service.id])]
          : currentAllowed.filter((entry) => entry !== service.id);
        await changeBot(
          bot.botId,
          { card: { allowed_mcp_servers: nextAllowed.length > 0 ? nextAllowed : undefined } },
          enabled
            ? `Allow ${bot.name} to use ${service.name}`
            : `Remove ${service.name} from ${bot.name}`,
        );
      }

      const existing = bindings[service.id];
      const engines = existing?.engines ?? service.defaultEngines;
      const cleanBots = (existing?.bots ?? []).filter((entry) => entry !== BOT_SCOPE_ALL);
      const nextBots = enabled
        ? [...new Set([...cleanBots, bot.botId])]
        : cleanBots.filter((entry) => entry !== bot.botId);
      const nextBinding: ExtensionBinding = { engines, bots: nextBots };
      setBindings((prev) => ({ ...prev, [service.id]: nextBinding }));
      await saveExtensionInstall({
        extensionId: service.id,
        installed: service.installedHere || installedIds.includes(service.id),
        ...nextBinding,
      });
      extensionsChanged.run();
      notify({
        message: enabled
          ? `${bot.name} can now use ${service.name}.`
          : `Removed ${service.name} from ${bot.name}.`,
      });
    } catch (error) {
      notify({ tone: "error", message: errorText(error) });
    } finally {
      setBusyId((prev) => (prev === service.id ? null : prev));
    }
  };

  return (
    <SettingsSection
      title="MCP services"
      description="Allowing an MCP service updates this Bot’s signed card and asks for confirmation."
      action={{ label: "Open Hub", onSelect: () => openHubSection("mcp-servers") }}
    >
      {services.length === 0 ? (
        <SettingsRow
          label="No MCP services installed"
          description="Connect or configure MCP servers in Hub to allow this Bot to use them."
        />
      ) : (
        services.map((service) => {
          const hubBots = (bindings[service.id]?.bots ?? []).filter(
            (entry) => entry !== BOT_SCOPE_ALL,
          );
          const enabled =
            cardAllowed.has(service.id) &&
            (service.installedHere ? hubBots.includes(bot.botId) : true);
          return (
            <SettingsRow
              key={service.id}
              leading={
                service.mark && hasMark(service.mark) ? <Mark of={service.mark} /> : undefined
              }
              label={service.name}
              description={service.source}
              compact
            >
              <Switch
                aria-label={`Allow ${bot.name} to use ${service.name}`}
                checked={enabled}
                disabled={busyId === service.id}
                onCheckedChange={(next) => void toggleService(service, next)}
              />
            </SettingsRow>
          );
        })
      )}
    </SettingsSection>
  );
}

/** Skills assigned to this Bot (available to its runs and in its `/` chat menu). */
export function BotSkillsSection({ bot }: { bot: StoredBotRecord }) {
  const { repos, installedIds, bindings, setBindings, managedSkills } = useHubExtensionsState();
  const [localSkills, setLocalSkills] = useState<ReturnType<typeof catalogRows>>([]);
  const [busyId, setBusyId] = useState<string | null>(null);
  const botsById = useBotsStore((state) => state.botsById);

  const allBotIds = useMemo(
    () =>
      Object.values(botsById)
        .filter((entry) => !entry.archived)
        .map((entry) => entry.botId),
    [botsById],
  );

  useEffect(() => {
    let active = true;
    const load = () =>
      void readLocalSkills()
        .then((found) => {
          if (active) setLocalSkills(found);
        })
        .catch(() => undefined);
    load();
    const stop = extensionsChanged.listen(load);
    return () => {
      active = false;
      stop();
    };
  }, []);

  const skills = useMemo<BotSkillItem[]>(() => {
    const out: BotSkillItem[] = [];
    const seenIds = new Set<string>();
    const managedPaths = new Set<string>();

    for (const skill of managedSkills) {
      seenIds.add(skill.skillId);
      if (skill.filePath) managedPaths.add(skill.filePath);
      out.push({
        id: skill.skillId,
        name: skill.name,
        source: managedSourceLabel(skill.sourceKind, skill.sourceRef),
        defaultEngines: [...OFFERED_ENGINES],
      });
    }

    for (const repo of repos) {
      if (repo.security.verdict === "blocked") continue;
      for (const ext of repo.extensions) {
        if (ext.kind !== "skill") continue;
        if (!installedIds.includes(ext.id) || seenIds.has(ext.id)) continue;
        seenIds.add(ext.id);
        out.push({
          id: ext.id,
          name: ext.name,
          source: `${repo.owner}/${repo.repo}`,
          defaultEngines: [...OFFERED_ENGINES],
        });
      }
    }

    for (const skill of localSkills) {
      if (skill.skillFilePath && managedPaths.has(skill.skillFilePath)) continue;
      const id = `local-skill:${skill.id}`;
      if (seenIds.has(id)) continue;
      seenIds.add(id);
      out.push({
        id,
        name: skill.name,
        source: "Local CLI",
        defaultEngines: skill.providers.map((provider) => provider.id),
      });
    }

    return out.sort((a, b) => a.name.localeCompare(b.name));
  }, [installedIds, localSkills, managedSkills, repos]);

  const toggleSkill = async (skill: BotSkillItem, enabled: boolean) => {
    setBusyId(skill.id);
    try {
      const existing = bindings[skill.id];
      const engines = existing?.engines ?? skill.defaultEngines;
      const nextBots = toggleBotInSkillScope(existing?.bots ?? [], bot.botId, enabled, allBotIds);
      const nextBinding: ExtensionBinding = { engines, bots: nextBots };
      setBindings((prev) => ({ ...prev, [skill.id]: nextBinding }));
      await saveExtensionInstall({
        extensionId: skill.id,
        installed: true,
        ...nextBinding,
      });
      extensionsChanged.run();
      notify({
        message: enabled
          ? `${bot.name} can now use ${skill.name}.`
          : `Turned off ${skill.name} for ${bot.name}.`,
      });
    } catch (error) {
      notify({ tone: "error", message: errorText(error) });
    } finally {
      setBusyId((prev) => (prev === skill.id ? null : prev));
    }
  };

  return (
    <SettingsSection
      title="Skills"
      description="Assigned skills are available to this Bot and in its / menu."
      action={{
        label: "Open Hub",
        onSelect: () => requestOpenRoute(hubRoute("extensions")),
      }}
    >
      {skills.length === 0 ? (
        <SettingsRow
          label="No skills installed"
          description="Add or import skills in Hub to assign them to this Bot."
        />
      ) : (
        skills.map((skill) => {
          const hubBots = bindings[skill.id]?.bots ?? [];
          const enabled = isSkillAssignedToBot(hubBots, bot.botId);
          const allBots = hubBots.includes(BOT_SCOPE_ALL);
          return (
            <SettingsRow
              key={skill.id}
              label={skill.name}
              description={allBots ? `${skill.source}, all bots` : skill.source}
              compact
            >
              <Switch
                aria-label={`Enable ${skill.name} for ${bot.name}`}
                checked={enabled}
                disabled={busyId === skill.id}
                onCheckedChange={(next) => void toggleSkill(skill, next)}
              />
            </SettingsRow>
          );
        })
      )}
    </SettingsSection>
  );
}
