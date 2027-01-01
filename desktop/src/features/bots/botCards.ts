import type { BotCardSpec } from "@misty/agent-kit/bots/botCardTypes";
import { isRaisingBotPowers } from "@misty/agent-kit/bots/botCardWords";
import { computersForBots, engineOn, firstBotCard, leadBot } from "@misty/agent-kit/bots/botSetup";
import {
  confirmed,
  getServerBot,
  listServerBots,
  saveSignedBot,
  type SaveSignedBotInput,
} from "@misty/agent-kit/bots/botsApi";
import { makeConversationId } from "@misty/agent-kit/bots/botConversations";
import type { TrustedDeviceRecord } from "@misty/core/devices/deviceTrustTypes";
import { DOMAIN_BOT_CARD, botCardSignPayload } from "@misty/core/devices/signedRecords";
import { notify, pickFreeBotFace } from "@misty-ui/desktop";
import { apiRequest } from "@api/client/request";
import { createBotId, useBotsStore, type StoredBotRecord } from "@features/agents/sessions";
import { checkBiometricAvailability, signDeviceRecordWithBiometrics } from "@api/native/agentControl";
import { errorText } from "@shared/lib/format";

/** Signs a card. One that lets the Bot do more needs the owner's finger, everything else is signed quietly. */
async function signCard(input: {
  account: string;
  botId: string;
  version: number;
  card: BotCardSpec;
  raising: boolean;
  reason: string;
}) {
  if (input.raising) {
    const status = await checkBiometricAvailability();
    if (!status.canRaiseBotPowers)
      throw new Error(
        status.reason || "Letting a Bot do more needs Touch ID or Face ID, on a Mac or a phone.",
      );
  }
  const signed = await signDeviceRecordWithBiometrics({
    accountId: input.account || "local",
    domain: DOMAIN_BOT_CARD,
    payloadJson: botCardSignPayload(input.botId, input.version, input.card),
    version: input.version,
    reason: input.reason,
    requireBiometric: input.raising,
  });
  return {
    card: input.card,
    card_version: input.version,
    card_signature: signed.signature,
    signed_by_device_id: signed.signerDeviceId,
  };
}

const topLevel = (card: BotCardSpec) => ({
  provider: card.provider,
  model: card.model,
  instructions: card.job,
  default_device_id: card.default_device_id,
  usual_space_id: card.usual_space_id,
  permission_mode: card.permission_mode,
  daily_minutes_limit: card.daily_minutes_limit,
  daily_usd_limit_cents: card.daily_usd_limit_cents,
});

export interface BotChange {
  name?: string;
  avatar?: string;
  card?: Partial<BotCardSpec>;
}

/** Saves a change to a Bot, on the newest card this window knows. */
export async function changeBot(
  botId: string,
  change: BotChange,
  reason?: string,
): Promise<StoredBotRecord> {
  const bot = useBotsStore.getState().botsById[botId];
  if (!bot) throw new Error("This Bot was deleted.");
  const card = { ...bot.card, ...change.card };
  const signed = await signCard({
    account: bot.account,
    botId,
    version: (bot.cardVersion || 0) + 1,
    card,
    raising: bot.requiresReconfirm || isRaisingBotPowers(bot.card, card),
    reason: reason ?? `Change ${bot.name}`,
  });
  const saved = await saveSignedBot(apiRequest, {
    id: botId,
    thread_id: bot.sessionId,
    name: change.name?.trim() || bot.name,
    avatar: change.avatar ?? bot.avatar ?? "",
    ...topLevel(card),
    ...signed,
    ...confirmed({ requires_reconfirm: bot.requiresReconfirm }),
    expected_revision: bot.revision,
  });
  return useBotsStore.getState().applySignedBot(saved);
}

const tellFailure = (error: unknown) => notify({ tone: "error", message: errorText(error) });

/** Saves a change where the owner made it, says so in `words` and offers to take it back. */
export async function saveBotChange(
  bot: StoredBotRecord,
  change: BotChange,
  words: string,
): Promise<void> {
  const before: BotChange = {
    ...(change.name === undefined ? {} : { name: bot.name }),
    ...(change.avatar === undefined ? {} : { avatar: bot.avatar ?? "" }),
    ...(change.card
      ? {
          card: Object.fromEntries(
            Object.keys(change.card).map((key) => [key, bot.card[key as keyof BotCardSpec]]),
          ),
        }
      : {}),
  };
  try {
    await changeBot(bot.botId, change);
    notify({
      message: words,
      action: {
        label: "Undo",
        onSelect: () => void changeBot(bot.botId, before).catch(tellFailure),
      },
    });
  } catch (error) {
    tellFailure(error);
  }
}

/** Pauses or resumes a Bot on the server by toggling `disabled` on its signed record. */
export async function setBotDisabled(
  bot: StoredBotRecord,
  disabled: boolean,
): Promise<StoredBotRecord> {
  const signed = await signCard({
    account: bot.account,
    botId: bot.botId,
    version: (bot.cardVersion || 0) + 1,
    card: bot.card,
    raising: false,
    reason: disabled ? `Pause ${bot.name}` : `Resume ${bot.name}`,
  });
  const saved = await saveSignedBot(apiRequest, {
    id: bot.botId,
    thread_id: bot.sessionId,
    name: bot.name,
    avatar: bot.avatar ?? "",
    ...topLevel(bot.card),
    ...signed,
    disabled,
    expected_revision: bot.revision,
  } as SaveSignedBotInput);
  return useBotsStore.getState().applySignedBot(saved);
}

/** Archives or unarchives a Bot with Undo support. */
export async function archiveBot(bot: StoredBotRecord, archived: boolean): Promise<boolean> {
  try {
    const signed = await signCard({
      account: bot.account,
      botId: bot.botId,
      version: (bot.cardVersion || 0) + 1,
      card: bot.card,
      raising: false,
      reason: archived ? `Archive ${bot.name}` : `Restore ${bot.name}`,
    });
    const saved = await saveSignedBot(apiRequest, {
      id: bot.botId,
      thread_id: bot.sessionId,
      name: bot.name,
      avatar: bot.avatar ?? "",
      ...topLevel(bot.card),
      ...signed,
      archived,
      expected_revision: bot.revision,
    });
    const updated = useBotsStore.getState().applySignedBot(saved);
    notify({
      message: archived ? `Archived ${bot.name}` : `Restored ${bot.name}`,
      action: {
        label: "Undo",
        onSelect: () => void archiveBot(updated, !archived),
      },
    });
    return true;
  } catch (error) {
    tellFailure(error);
    return false;
  }
}

/** Creates a duplicate copy of a Bot with its own fresh chat thread. */
export async function cloneBot(bot: StoredBotRecord): Promise<StoredBotRecord | null> {
  try {
    const copyName = `${bot.name} Copy`;
    const cloned = await createBot({
      account: bot.account,
      name: copyName,
      card: { ...bot.card },
    });
    notify({ message: `Created copy “${cloned.name}”.` });
    return cloned;
  } catch (error) {
    tellFailure(error);
    return null;
  }
}

/** Deletes a Bot where the owner asked for it, with Undo. Says whether it is gone. */
export async function removeBot(bot: StoredBotRecord): Promise<boolean> {
  try {
    const bringBack = await deleteBot(bot);
    notify({
      message: `Deleted ${bot.name}`,
      action: { label: "Undo", onSelect: () => void bringBack().catch(tellFailure) },
    });
    return true;
  } catch (error) {
    tellFailure(error);
    return false;
  }
}

/** Deletes a Bot, and hands back the way to bring it back as it was. */
export async function deleteBot(bot: StoredBotRecord): Promise<() => Promise<void>> {
  await useBotsStore.getState().deleteBot(bot.botId);
  return async () => {
    const kept = await getServerBot(apiRequest, bot.botId);
    const signed = await signCard({
      account: bot.account,
      botId: bot.botId,
      version: kept.card_version + 1,
      card: bot.card,
      raising: false,
      reason: `Bring back ${bot.name}`,
    });
    const saved = await saveSignedBot(apiRequest, {
      id: bot.botId,
      thread_id: bot.sessionId,
      name: bot.name,
      avatar: bot.avatar ?? "",
      ...topLevel(bot.card),
      ...signed,
      archived: false,
      expected_revision: kept.revision,
    });
    useBotsStore.getState().applySignedBot(saved);
  };
}

const facesInUse = () =>
  Object.values(useBotsStore.getState().botsById).flatMap((bot) =>
    bot.avatar && !bot.archived ? [bot.avatar] : [],
  );

/** Makes a Bot. The card every Bot starts with needs no finger. */
export async function createBot(input: {
  account: string;
  name: string;
  avatar?: string;
  card: BotCardSpec;
  lead?: boolean;
}): Promise<StoredBotRecord> {
  const botId = createBotId();
  const signed = await signCard({
    account: input.account,
    botId,
    version: 1,
    card: input.card,
    raising: isRaisingBotPowers(null, input.card),
    reason: `Make ${input.name}`,
  });
  const saved = await saveSignedBot(apiRequest, {
    id: botId,
    thread_id: makeConversationId(),
    name: input.name.trim(),
    avatar: input.avatar || pickFreeBotFace(botId, facesInUse()),
    ...topLevel(input.card),
    ...signed,
    ...(input.lead ? { is_lead: true } : {}),
    expected_revision: 0,
  });
  return useBotsStore.getState().applySignedBot(saved);
}

/** Makes the lead Bot on the first computer that could run it. One the owner deleted stays gone. */
export async function ensureLeadBot(
  account: string,
  devices: readonly TrustedDeviceRecord[],
  currentDeviceId: string,
): Promise<void> {
  const here = computersForBots(devices, currentDeviceId).find(
    (device) => device.device_id === currentDeviceId,
  );
  if (!here) return;
  const engine = engineOn(here);
  if (!engine || (await listServerBots(apiRequest)).some((bot) => bot.is_lead)) return;
  await createBot({
    account,
    name: leadBot.name,
    card: firstBotCard({ ...leadBot, device_id: currentDeviceId }, engine),
    lead: true,
  });
}
