import { buddyPermissionsAPI } from "@api/native/ipc/buddy";
import { readHostProcesses, readHostResources } from "@api/native/hostResources";
import { isMistyCloud, useServerChoice } from "@api/deployment/serverChoice";
import { healthNames } from "@misty/core/account/serverInfo";
import { listUnifiedDevices, serverHost, useHostsStore } from "@features/account";
import {
  reachableServer,
  serverWizard,
  useServerActionStore,
  useServerWizardStore,
} from "@features/account/server-setup";
import {
  computeSyncSummary,
  syncAllNow,
  syncKindLabel,
  useSyncStatusStore,
} from "@features/account/sync";
import { thisComputerDeviceId } from "@features/agents";
import { engineName, OFFERED_ENGINES } from "@features/agents/engine-config/channels";
import { cliAPI } from "@features/agents/engine-config/clis";
import {
  readHostRemotesStatus,
  removeSshRemote,
  saveSshRemote,
  validateSshTarget,
} from "@features/build/sshHosts";
import { disk } from "@features/files/access";
import { readOwnStatus } from "@features/hub/ownServerStatus";
import { readSourceControlTools } from "@features/spaces/code-review/sourceControlTools";
import { errorText } from "@shared/lib/format";
import { hubRoute, hubSectionRoute, isHubSection, type HubPart } from "@shared/lib/hubRoute";
import { openPage } from "@app/desktop-shell/window-tools/openPage";
import { ownerPlace, text, waitFor, type Input } from "./shared";

const ITEMS_SHOWN = 12;
const PROCESSES_SHOWN = 10;

const sshServers = async () => (await readHostRemotesStatus()).filter(({ local }) => !local);

export const deviceTools = {
  async list() {
    const [devices, servers] = await Promise.all([
      Promise.all([useHostsStore.getState().load(), thisComputerDeviceId()]).then(
        ([rows, here]) => listUnifiedDevices(rows, here),
        () => null,
      ),
      sshServers().catch(() => null),
    ]);
    return {
      devices: (devices ?? [])
        .filter(({ revokedAt }) => !revokedAt)
        .map((device) => ({
          id: device.id,
          name: device.name,
          system: device.platform,
          kind: device.isComputer ? "computer" : "phone",
          thisComputer: device.isCurrent,
          online: device.online,
          ...(device.isComputer ? { runsAgentsNow: device.hostOnline, main: device.isMain } : {}),
          confirmed: Boolean(device.confirmedAt),
          lastSeen: device.lastSeenAt ?? null,
        })),
      ...(devices ? {} : { note: "The server didn't give the devices. Try again." }),
      servers: (servers ?? []).map(({ name, target, online, terminals, running, waiting }) => ({
        name,
        target,
        online,
        terminals,
        running,
        waiting,
      })),
      ownerDoes: `Only the owner adds, confirms or removes a device. ${ownerPlace("devices")}`,
    };
  },

  async addServer(input: Input) {
    const name = text(input.name);
    const target = validateSshTarget(text(input.target));
    if (!target) throw new Error("That isn't an SSH address. Use one such as dev@buildbox.");
    const taken = (await readHostRemotesStatus()).find((server) => server.name === name);
    if (taken?.target === target && !taken.local) return { name, target };
    if (taken) throw new Error(`There is a server named ${name} already. Pick another name.`);
    await saveSshRemote({ name, target });
    return { name, target, next: "devices_list says whether this computer reaches it." };
  },

  async removeServer(input: Input) {
    const name = text(input.name);
    if (!(await sshServers()).some((server) => server.name === name))
      throw new Error(`There is no SSH server named ${name}. Look with devices_list.`);
    await removeSshRemote(name);
    return { removed: name };
  },
};

/** The owner's own server as this computer reaches it, or why it can't. */
async function ownServer() {
  const { choice } = useServerChoice.getState();
  if (choice?.mode !== "server") throw new Error("Misty isn't connected to a server.");
  if (isMistyCloud(choice))
    throw new Error("This is Misty's own server, which Misty updates and backs up.");
  await useServerWizardStore.getState().load();
  const { info, error } = useServerWizardStore.getState();
  if (!info) throw new Error(error || "Misty couldn't read how to reach the server. Try again.");
  const reached = reachableServer(info.saved, serverHost(choice.url));
  if (!reached)
    throw new Error(
      `This computer doesn't reach the server with SSH. Its owner connects it first. ${ownerPlace("server")}`,
    );
  const { status } = await readOwnStatus().catch(() => ({ status: null }));
  return { address: reached.address, status };
}

async function startOnServer(action: "update" | "backup") {
  const { address, status } = await ownServer();
  const { runs, start } = useServerActionStore.getState();
  if (runs[address]?.running)
    throw new Error("Other work runs on the server already. Look with server_status.");
  if (action === "update" && status && !status.update.available)
    return { started: false, note: `The server has the newest version, ${status.version}.` };
  void start(address, action, () => serverWizard[action](address));
  return { started: true, note: "It takes some minutes. server_status says how it goes." };
}

export const serverTools = {
  async status() {
    const { choice } = useServerChoice.getState();
    const sync = useSyncStatusStore.getState();
    const summary = computeSyncSummary(sync.items, sync.lastGlobalSyncAt);
    const syncing = {
      online: sync.networkOnline,
      state: summary.state,
      waiting: summary.pendingCount,
      failed: summary.errorCount,
      items: summary.unsyncedItems.slice(0, ITEMS_SHOWN).map((item) => ({
        name: item.title,
        kind: syncKindLabel(item.kind),
        state: item.state,
        ...(item.errorMessage ? { problem: item.errorMessage } : {}),
      })),
    };
    if (choice?.mode !== "server") return { connected: false, sync: syncing };
    const host = serverHost(choice.url);
    const cloud = isMistyCloud(choice);
    const read = await readOwnStatus().then(
      ({ status }) => ({ status, problem: "" }),
      (error: unknown) => ({ status: null, problem: errorText(error) }),
    );
    const { status } = read;
    await useServerWizardStore.getState().load();
    const reached = reachableServer(useServerWizardStore.getState().info?.saved ?? [], host);
    const run = reached && useServerActionStore.getState().runs[reached.address];
    return {
      connected: true,
      server: host,
      lookedAfterBy: cloud ? "Misty" : status ? "The owner" : "The server's owner",
      ...(read.problem ? { problem: read.problem } : {}),
      ...(status
        ? {
            version: status.version,
            startedAt: status.started_at,
            health: status.health.map(({ id, ok, detail }) => ({
              part: healthNames[id] ?? id,
              ok,
              detail,
            })),
            backup: {
              last: status.backups.last_at,
              ok: status.backups.ok,
              detail: status.backups.detail,
            },
            update: { available: status.update.available, newest: status.update.latest },
            reachedFromHere: Boolean(reached),
          }
        : {}),
      ...(run
        ? {
            work: {
              action: run.action,
              running: run.running,
              ok: run.running ? null : Boolean(run.done?.ok),
              stages: run.stages.map(({ id, state }) => ({ id, state })),
              problems: run.problems.map(({ what, fix }) => ({ what, fix })),
            },
          }
        : {}),
      sync: syncing,
    };
  },

  async sync() {
    const end = await waitFor(syncAllNow());
    if (!end.finished) return { note: "It still syncs. server_status says how it goes." };
    if (!end.value.ok) throw new Error(end.value.error ?? "Not everything could sync. Try again.");
    return { synced: true };
  },

  update: () => startOnServer("update"),
  backUp: () => startOnServer("backup"),
};

export const healthTools = {
  async report() {
    const quiet = <T>(work: Promise<T>) => work.catch(() => null);
    const [resources, processes, programs, access, allowed, agents] = await Promise.all([
      quiet(readHostResources(true)),
      quiet(readHostProcesses()),
      quiet(readSourceControlTools()),
      quiet(disk.granted()),
      quiet(buddyPermissionsAPI.permissions()),
      Promise.all(
        OFFERED_ENGINES.map(async (id) => {
          const [status, signIn] = await Promise.all([
            quiet(cliAPI.status(id)),
            id === "gemini" ? null : quiet(cliAPI.signedIn(id)),
          ]);
          return {
            name: engineName(id),
            installed: status?.installed ?? null,
            version: status?.localVersion ?? null,
            signedIn: signIn?.signedIn ?? null,
          };
        }),
      ),
    ]);
    const { networkOnline } = useSyncStatusStore.getState();
    const working = agents.filter(({ installed }) => installed);
    const problems = [
      ...(networkOnline ? [] : ["This computer is offline."]),
      ...(working.length ? [] : ["No agent program is installed. engines_update installs one."]),
      ...working
        .filter(({ signedIn }) => signedIn === false)
        .map(({ name }) => `The owner isn't signed in to ${name}. ${ownerPlace("engines-clis")}`),
      ...(programs?.git === "missing" ? ["Git isn't installed on this computer."] : []),
      ...(access === "off"
        ? [
            `Files can't open this computer until the owner allows it. ${ownerPlace("files-access")}`,
          ]
        : []),
      ...(resources?.disk && resources.disk.freeBytes < resources.disk.totalBytes * 0.05
        ? ["Little space is left on this computer's drive."]
        : []),
    ];
    return {
      problems,
      online: networkOnline,
      agents,
      programs,
      computer: resources && {
        cpuPercent: resources.cpuPercent,
        cpuCount: resources.cpuCount,
        memoryUsed: resources.memoryUsed,
        memoryTotal: resources.memoryTotal,
        disk: resources.disk ?? null,
      },
      busiest: (processes ?? [])
        .toSorted((a, b) => b.cpuPercent - a.cpuPercent)
        .slice(0, PROCESSES_SHOWN)
        .map(({ name, kind, cpuPercent, memoryBytes }) => ({
          name,
          kind,
          cpuPercent,
          memoryBytes,
        })),
      filesAccess: access,
      allowed: allowed && {
        controlTheComputer: allowed.accessibility,
        seeTheScreen: allowed.screenRecording,
        microphone: allowed.microphone ?? null,
      },
    };
  },
};

/** What only the owner can do in a part of the Hub, for the agent to tell them. */
const ownerDoes: Record<HubPart, string> = {
  extensions: "sign in to a connected app, and agree to what a Chrome extension can do",
  agents: "sign in to an agent program, and add a channel with its key",
  permits: "change what agents may do",
  devices: "add, confirm or remove a device",
  storage: "connect storage, allow Files, and choose where backups go",
  git: "sign in to GitHub or GitLab",
  server: "connect or set up a server",
  health: "report a problem",
};

export const openHub = (input: Input) => {
  const section = text(input.section);
  const route = isHubSection(section) ? hubSectionRoute(section) : hubRoute(section as HubPart);
  const part = new URLSearchParams(route.split("?")[1]).get("part") as HubPart;
  if (!Object.hasOwn(ownerDoes, part))
    throw new Error(`The Hub has no part "${section}". Use ${Object.keys(ownerDoes).join(", ")}.`);
  const { opened } = openPage(route, false);
  return {
    opened,
    ownerHasTo: `Here only the owner can ${ownerDoes[part]}. Tell them what to do.`,
  };
};
