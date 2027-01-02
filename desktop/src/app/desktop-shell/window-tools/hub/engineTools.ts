import {
  accountProfilesAPI,
  notifyAccountProfilesChanged,
  type UpdateProfileInput,
} from "@api/native/accountProfiles";
import { cliManageAPI, notifyCliManageChanged } from "@api/native/cliManage";
import {
  DEFAULT_MODEL_SELECTION_GUIDE,
  listKnownLocalGuideFolders,
  MAX_GUIDE_CHARS,
  normalizeGuideFolderPath,
  readModelSelectionGuides,
  setGlobalModelSelectionGuide,
  setWorkspaceModelSelectionGuide,
} from "@api/native/modelSelectionGuide";
import { agentAccountId } from "@features/agents";
import { engineModels } from "@features/agents/engineCatalog";
import {
  changeChannels,
  channelsAPI,
  type EngineChannels,
  engineName,
  engineSpec,
  EXTRA_PROVIDER_ENGINES,
  OFFERED_ENGINES,
  providerEntries,
  PSEUDO_DISABLED,
  PSEUDO_LOCAL,
  supportsAccountProfiles,
} from "@features/agents/engine-config/channels";
import { cliAPI, installCli, refreshCliStatus } from "@features/agents/engine-config/clis";
import {
  changeEngineSettings,
  engineSettingsAPI,
} from "@features/agents/engine-config/engine-setup";
import { has, ownerPlace, plainAddress, text, waitFor, type Input } from "./shared";

/** What an agent calls the program's own sign-in, among its channels. */
const OWN_CHANNEL = "own";
const VERSIONS_SHOWN = 20;
const MODELS_MOST = 200;

function engineIn(input: Input): string {
  const engine = text(input.engine);
  if (![...OFFERED_ENGINES, ...EXTRA_PROVIDER_ENGINES].includes(engine))
    throw new Error(`There is no agent program "${engine}". Look with engines_list.`);
  return engine;
}

const isEnabled = (engine: string, section: EngineChannels | undefined) =>
  section?.current !== PSEUDO_DISABLED && (engine !== "gemini" || section?.enabled === true);

const sectionOf = async (engine: string) =>
  (await channelsAPI.list()).find((section) => section.engine === engine);

/** The program on this computer, and whether the owner is signed in to it. What can't be read is left out. */
async function programOf(engine: string) {
  const [status, signIn] = await Promise.all([
    cliAPI.status(engine).catch(() => null),
    engine === "gemini" ? null : cliAPI.signedIn(engine).catch(() => null),
  ]);
  return {
    installed: status?.installed ?? null,
    version: status?.localVersion ?? null,
    ...(typeof signIn?.signedIn === "boolean" ? { signedIn: signIn.signedIn } : {}),
  };
}

/** A channel without its key or anything else of its settings. */
const shownChannels = (engine: string, section: EngineChannels | undefined) => {
  const current = section?.current || PSEUDO_LOCAL;
  return [
    {
      id: OWN_CHANNEL,
      name: `${engineName(engine)}'s own sign-in`,
      inUse: current === PSEUDO_LOCAL,
    },
    ...providerEntries(engine, section).map(({ id, name, remark, baseUrl, model, hasKey }) => ({
      id,
      name,
      ...(remark ? { note: remark } : {}),
      address: plainAddress(baseUrl),
      ...(model ? { model } : {}),
      hasKey,
      inUse: current === id,
    })),
  ];
};

async function needChannel(engine: string, channelId: string) {
  if (engine === "gemini") throw new Error("Gemini has only its own sign-in, so no channels.");
  const section = await sectionOf(engine);
  if (channelId !== OWN_CHANNEL && !section?.channels.some(({ id }) => id === channelId))
    throw new Error(
      `${engineName(engine)} has no such channel. engines_get lists them. The owner adds one with its key. ${ownerPlace("engines-channels")}`,
    );
  return section;
}

const installing = new Set<string>();

export const engineTools = {
  async list() {
    const sections = await channelsAPI.list();
    const one = (id: string) => sections.find(({ engine }) => engine === id);
    const engines = await Promise.all(
      OFFERED_ENGINES.map(async (id) => ({
        id,
        name: engineName(id),
        offered: isEnabled(id, one(id)),
        ...(await programOf(id)),
      })),
    );
    return {
      engines,
      // Misty starts no chats with these, and keeps only their channels.
      withChannelsOnly: EXTRA_PROVIDER_ENGINES.map((id) => ({
        id,
        name: engineName(id),
        channels: one(id)?.channels.length ?? 0,
      })).filter(({ channels }) => channels),
      signingIn: `Only the owner signs in. ${ownerPlace("engines-clis")}`,
    };
  },

  async get(input: Input) {
    const engine = engineIn(input);
    const [program, section, info, available, models, settings, accounts] = await Promise.all([
      programOf(engine),
      sectionOf(engine),
      cliManageAPI.info(engine).catch(() => null),
      cliManageAPI.availableVersions(engine).catch(() => null),
      engineModels(engine),
      engineSettingsAPI.get().catch(() => null),
      supportsAccountProfiles(engine) ? accountProfilesAPI.list(engine).catch(() => []) : [],
    ]);
    return {
      id: engine,
      name: engineName(engine),
      offered: isEnabled(engine, section),
      ...program,
      ...(info?.managedSupported
        ? {
            autoUpdate: info.autoUpdate,
            uses: info.binarySource,
            versions: {
              inUse: info.activeVersion,
              installed: info.installedVersions.map(({ version }) => version),
              newest: available?.latest ?? null,
              available: available?.versions.slice(0, VERSIONS_SHOWN) ?? [],
            },
          }
        : { installs: "The owner installs and updates it themselves." }),
      models: models.map(({ id, label, default: isDefault, defaultEffort, efforts }) => ({
        id,
        label,
        ...(isDefault ? { default: true } : {}),
        ...(efforts?.length ? { efforts: efforts.map((effort) => effort.id) } : {}),
        ...(defaultEffort ? { defaultEffort } : {}),
      })),
      addedModels: settings?.customModels?.[engine] ?? [],
      ...(engine === "gemini" ? {} : { channels: shownChannels(engine, section) }),
      accounts: accounts.map(({ id, name, enabled, signedIn }) => ({
        id,
        name,
        enabled,
        signedIn,
      })),
    };
  },

  async setEnabled(input: Input) {
    const engine = engineIn(input);
    const on = input.enabled === true;
    await changeChannels(() => channelsAPI.setEnabled(engine, on));
    return { engine, offered: on };
  },

  async update(input: Input) {
    const engine = engineIn(input);
    const name = engineName(engine);
    const info = await cliManageAPI.info(engine);
    if (!info.managedSupported)
      throw new Error(
        `Misty can't install ${name}. The owner does it themselves${engineSpec(engine)?.docs ? `, as ${engineSpec(engine)?.docs} says` : ""}.`,
      );
    if (installing.has(engine))
      throw new Error(`${name} is being installed already. Look with engines_get.`);
    installing.add(engine);
    const work = installCli(engine, text(input.version) || "latest")
      .then(async ({ version }) => {
        await refreshCliStatus(engine);
        return version;
      })
      .finally(() => installing.delete(engine));
    const end = await waitFor(work);
    return end.finished
      ? { engine, installed: end.value }
      : { engine, note: "It is still being installed. Look with engines_get later." };
  },

  async configure(input: Input) {
    const engine = engineIn(input);
    const name = engineName(engine);
    const changed: Record<string, unknown> = {};
    if (!has(input, "autoUpdate") && !has(input, "models"))
      throw new Error("Say what to change: autoUpdate, models or both.");
    let models: string[] | undefined;
    if (Array.isArray(input.models)) {
      models = [...new Set(input.models.map(text).filter(Boolean))];
      if (models.length > MODELS_MOST) throw new Error(`Add at most ${MODELS_MOST} models.`);
    }
    if (has(input, "autoUpdate")) {
      const { managedSupported } = await cliManageAPI.info(engine);
      if (!managedSupported)
        throw new Error(`Misty doesn't install ${name}, so it can't keep it up to date.`);
      const { autoUpdate } = await cliManageAPI.saveLaunchConfig(engine, {
        autoUpdate: input.autoUpdate === true,
      });
      notifyCliManageChanged();
      changed.autoUpdate = autoUpdate;
    }
    if (models) {
      const added = models;
      await changeEngineSettings((settings) => ({
        ...settings,
        customModels: { ...settings.customModels, [engine]: added },
      }));
      changed.addedModels = added;
    }
    return { engine, ...changed };
  },

  async useChannel(input: Input) {
    const engine = engineIn(input);
    const channelId = text(input.channelId);
    const section = await needChannel(engine, channelId);
    if (!isEnabled(engine, section))
      throw new Error(`${engineName(engine)} is off. Turn it on with engines_set_enabled first.`);
    await changeChannels(() =>
      channelsAPI.setCurrent(engine, channelId === OWN_CHANNEL ? PSEUDO_LOCAL : channelId),
    );
    return { engine, inUse: channelId };
  },

  async removeChannel(input: Input) {
    const engine = engineIn(input);
    const channelId = text(input.channelId);
    if (channelId === OWN_CHANNEL)
      throw new Error("A program's own sign-in can't be removed. The owner signs out of it.");
    await needChannel(engine, channelId);
    await changeChannels(() => channelsAPI.remove(engine, channelId));
    return { engine, removed: channelId };
  },

  async updateAccount(input: Input) {
    const engine = engineIn(input);
    const id = text(input.accountId);
    const change: UpdateProfileInput = {
      ...(text(input.name) ? { name: text(input.name) } : {}),
      ...(has(input, "enabled") ? { enabled: input.enabled === true } : {}),
    };
    if (!Object.keys(change).length) throw new Error("Say what to change: name, enabled or both.");
    const accounts = supportsAccountProfiles(engine) ? await accountProfilesAPI.list(engine) : [];
    if (!accounts.some((account) => account.id === id))
      throw new Error(
        `${engineName(engine)} has no such account here. engines_get lists them. Only the owner adds one and signs in.`,
      );
    await accountProfilesAPI.update(engine, id, change);
    notifyAccountProfilesChanged();
    return { engine, accountId: id, ...change };
  },

  async guide() {
    const { globalGuide, workspaceGuides } = await readModelSelectionGuides();
    return {
      text: globalGuide,
      ...(globalGuide ? {} : { example: DEFAULT_MODEL_SELECTION_GUIDE }),
      folders: Object.entries(workspaceGuides).map(([path, guide]) => ({ path, text: guide })),
    };
  },

  async setGuide(input: Input) {
    const guide = text(input.text);
    if (guide.length > MAX_GUIDE_CHARS)
      throw new Error(`The guide is too long. Keep it under ${MAX_GUIDE_CHARS} characters.`);
    // A change builds on what is saved, so that is read first.
    await readModelSelectionGuides();
    const path = normalizeGuideFolderPath(text(input.path));
    if (!path) {
      setGlobalModelSelectionGuide(guide);
      return { saved: "For all work" };
    }
    const folders = await listKnownLocalGuideFolders(agentAccountId());
    if (!folders.some((folder) => folder.path === path))
      throw new Error(
        `"${path}" isn't a folder in Build on this computer. Look with build_list_folders.`,
      );
    setWorkspaceModelSelectionGuide(path, guide);
    return { saved: path };
  },
};
