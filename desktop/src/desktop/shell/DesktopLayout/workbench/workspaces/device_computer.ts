import {
  computerSettings,
  type ComputerRequests,
  type ComputerSettingId,
  type ComputerSettings,
} from "@misty/work/host/computer_requests";
import { Refused } from "@misty/work/host/refused";
import { readHostRemoteControlAudit, setHostRemoteControl } from "@/features/account";
import {
  aiSurfaceAPI,
  defaultChoices,
  grantsAPI,
  listEngines,
  setKeepAwakeForAgents,
} from "@/features/agents";
import { OFFERED_ENGINES } from "@/features/engine-config/channels";
import { cliAPI } from "@/features/engine-config/clis";
import { disk } from "@/features/files";
import {
  effectiveValues,
  settingDefinitions,
  useDevicePreferences,
  writeDevicePreference,
} from "@/features/settings/preference_access";
import { liveAgentName } from "@/shared/lib/live_agents_port";
import { refreshWatchedCachedResources } from "@/api/cache/cached_resource";
import type { Owner } from "./open_workspace";

const LOG_ENTRIES = 100;
const settingIds = Object.keys(computerSettings) as ComputerSettingId[];
const REMOVED_AGENT = "An agent that was removed";

function readSettings(): ComputerSettings {
  const { state } = useDevicePreferences.getState();
  if (!state) throw new Refused("Settings on that computer are still loading. Try again shortly.");
  const values = effectiveValues(state);
  const defaults = new Map(settingDefinitions.map((item) => [item.id, item.default]));
  return Object.fromEntries(
    settingIds.map((id) => [id, values[id] ?? defaults.get(id)]),
  ) as ComputerSettings;
}

/** A computer's own settings, as the owner's other devices read and change them. */
export const computerAnswers: {
  [Op in keyof ComputerRequests]: (
    owner: Owner,
    args: ComputerRequests[Op]["args"],
  ) => Promise<ComputerRequests[Op]["answer"]>;
} = {
  "computer.settings": async () => {
    const [engines, awake] = await Promise.all([listEngines(), aiSurfaceAPI.settings()]);
    return {
      settings: readSettings(),
      engines: defaultChoices(engines).map(({ id, name }) => ({ id, name })),
      keepAwake: awake.settings.keep_awake_for_agents ?? true,
    };
  },
  "computer.settings.change": async (_owner, change) => {
    if ("keepAwake" in change) {
      const { settings } = await aiSurfaceAPI.updateKeepAwake(change.keepAwake === true);
      setKeepAwakeForAgents(settings.keep_awake_for_agents ?? change.keepAwake);
      return null;
    }
    // Only what is listed can be changed from elsewhere. The setting itself checks the value.
    if (!Object.hasOwn(computerSettings, change.id))
      throw new Refused("That setting can only be changed on that computer.");
    await writeDevicePreference(change.id, change.value, { stage: false });
    return null;
  },
  "computer.agents": async () => ({
    agents: await Promise.all(
      OFFERED_ENGINES.map(async (id) => {
        const [status, signIn] = await Promise.all([
          cliAPI.status(id),
          id === "gemini" ? null : cliAPI.signedIn(id).catch(() => null),
        ]);
        return {
          id,
          installed: status.installed,
          version: status.localVersion ?? undefined,
          signedIn: signIn?.signedIn ?? undefined,
        };
      }),
    ),
  }),
  "computer.permissions": async () => {
    const [{ grants }, folders] = await Promise.all([grantsAPI.list(), disk.folderAccess()]);
    return {
      approvals: grants.map((grant) => ({
        id: grant.id,
        agent: grant.agent_name || "Agent",
        label: grant.label,
        lastUsedAt: grant.last_used_at,
      })),
      folders: folders.map((folder) => ({
        ...folder,
        agent: liveAgentName(folder.agentId) || REMOVED_AGENT,
      })),
    };
  },
  "computer.permissions.forget": async (_owner, what) => {
    if ("approval" in what) {
      await grantsAPI.revoke(what.approval);
      await refreshWatchedCachedResources("agents/grants");
      return null;
    }
    const folder = (await disk.folderAccess()).find(
      (item) =>
        item.agentId === what.agentId && item.path === what.path && item.computer === what.computer,
    );
    if (folder) await disk.removeFolderAccess(folder);
    await refreshWatchedCachedResources("agents/folder-grants:");
    return null;
  },
  "computer.log": async () => ({
    entries: (await readHostRemoteControlAudit(LOG_ENTRIES)).map((entry) => ({
      at: entry.at_ms,
      from: entry.from_device_id,
      op: entry.op,
      about: (entry.subject || entry.detail).slice(0, 200),
      outcome: entry.outcome,
    })),
  }),
  "computer.access.off": async () => {
    // The answer goes out first: once this is off, nothing more leaves for the device that asked.
    setTimeout(() => {
      void setHostRemoteControl(false)
        .then(() => writeDevicePreference("remote.allow_control", false, { stage: false }))
        .catch((error: unknown) => console.warn("Access couldn't be turned off.", error));
    }, 1000);
    return null;
  },
};
