import { useCallback, useEffect, useMemo, useState } from "react";
import { Plus, RefreshCw, Users } from "lucide-react";
import {
  ActivitySection,
  Badge,
  BotIcon,
  Button,
  Checkbox,
  Field,
  FieldError,
  IconButton,
  Input,
  OptionSelect,
  RowTools,
  Surface,
  Text,
  Textarea,
  notify,
} from "@misty-ui/desktop";
import { createBotExchangesApi } from "@misty/agent-kit/bots/botExchangesApi";
import type { BotGroupMessageRecord, BotGroupRecord } from "@misty/agent-kit/bots/botExchangeTypes";
import { sayInBotGroup } from "@misty/agent-kit/bots/botErrands";
import { apiRequest } from "@api/client/request";
import { signHostRequest } from "@features/account/remoteDevices";
import { useBotsStore } from "@features/agents/sessions";
import { errorText } from "@shared/lib/format";
import { useBotNews } from "./useBotNews";

const MIN_BOTS = 2;
const MAX_BOTS = 10;
const ALL_BOTS_VALUE = "__auto__";

export function BotGroupChatView() {
  const botsById = useBotsStore((state) => state.botsById);
  const ownedBots = useMemo(
    () =>
      Object.values(botsById)
        .filter((item) => !item.archived)
        .sort((a, b) => a.name.localeCompare(b.name)),
    [botsById],
  );
  const api = useMemo(() => createBotExchangesApi(apiRequest), []);

  const [groups, setGroups] = useState<BotGroupRecord[]>([]);
  const [activeGroupId, setActiveGroupId] = useState<string | null>(null);
  const [messages, setMessages] = useState<BotGroupMessageRecord[]>([]);
  const [creating, setCreating] = useState(false);
  const [groupName, setGroupName] = useState("");
  const [pickedIds, setPickedIds] = useState<string[]>([]);
  const [targetBotId, setTargetBotId] = useState<string>(ALL_BOTS_VALUE);
  const [draft, setDraft] = useState("");
  const [formError, setFormError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  const loadGroups = useCallback(async () => {
    try {
      const list = (await api.listGroups()).filter((g) => !g.archived_at);
      setGroups(list);
      setActiveGroupId((prev) => prev ?? list[0]?.id ?? null);
    } catch (err) {
      notify({ tone: "error", message: errorText(err) });
    }
  }, [api]);

  const loadMessages = useCallback(
    async (groupId: string) => {
      try {
        const list = await api.listGroupMessages(groupId, { limit: 50 });
        setMessages(list);
      } catch (err) {
        notify({ tone: "error", message: errorText(err) });
      }
    },
    [api],
  );

  useEffect(() => {
    void loadGroups();
  }, [loadGroups]);

  useEffect(() => {
    if (activeGroupId) void loadMessages(activeGroupId);
    else setMessages([]);
  }, [activeGroupId, loadMessages]);
  useBotNews("bot_group", (id) => {
    if (activeGroupId && (!id || id === activeGroupId)) void loadMessages(activeGroupId);
    else void loadGroups();
  });

  const activeGroup = groups.find((g) => g.id === activeGroupId) ?? null;

  function togglePickedBot(botId: string) {
    setPickedIds((prev) =>
      prev.includes(botId) ? prev.filter((id) => id !== botId) : [...prev, botId],
    );
  }

  async function handleCreateGroup() {
    if (!groupName.trim()) {
      setFormError("Name this Bot group.");
      return;
    }
    if (pickedIds.length < MIN_BOTS || pickedIds.length > MAX_BOTS) {
      setFormError(`Choose between ${MIN_BOTS} and ${MAX_BOTS} of your own Bots.`);
      return;
    }
    setBusy(true);
    setFormError(null);
    try {
      const created = await api.createGroup({
        name: groupName.trim(),
        bot_ids: pickedIds,
      });
      setGroups((prev) => [created, ...prev]);
      setActiveGroupId(created.id);
      setCreating(false);
      setGroupName("");
      setPickedIds([]);
    } catch (err) {
      setFormError(errorText(err));
    } finally {
      setBusy(false);
    }
  }

  async function handleSend() {
    if (!activeGroup || !draft.trim()) return;
    setBusy(true);
    try {
      const body = draft.trim();
      let resolvedTarget = targetBotId === ALL_BOTS_VALUE ? undefined : targetBotId;
      if (!resolvedTarget) {
        // The longest name first, so "@Ada Two" isn't taken for Ada.
        resolvedTarget = activeGroup.bot_ids
          .flatMap((id) => botsById[id] ?? [])
          .sort((a, b) => b.name.length - a.name.length)
          .find((item) => body.toLowerCase().includes(`@${item.name.toLowerCase()}`))?.botId;
      }
      const target = resolvedTarget ? botsById[resolvedTarget] : undefined;
      const sent = await sayInBotGroup(apiRequest, signHostRequest, {
        group: activeGroup,
        bot: target && {
          id: target.botId,
          name: target.name,
          default_device_id: target.defaultDeviceId,
        },
        text: body,
      });
      setMessages((prev) => [...prev.filter((item) => item.id !== sent.id), sent]);
      setDraft("");
    } catch (err) {
      notify({ tone: "error", message: errorText(err) });
    } finally {
      setBusy(false);
    }
  }

  return (
    <ActivitySection
      title="Bot groups"
      subject={groups.length > 0 ? String(groups.length) : undefined}
      end={
        <RowTools>
          <IconButton label="Refresh Bot groups" onClick={() => void loadGroups()}>
            <RefreshCw />
          </IconButton>
          <IconButton label="New Bot group" onClick={() => setCreating((v) => !v)}>
            <Plus />
          </IconButton>
        </RowTools>
      }
    >
      <div className="flex flex-col gap-3" data-testid="bot-group-chat-view">
        {creating ? (
          <Surface tone="card" edge="hairline" radius="xl" className="flex flex-col gap-3 p-3">
            <Text size="caption" tone="muted" wrap>
              Private to you. Pick 2 to 10 of your own Bots to collaborate together.
            </Text>
            <Field label="Group name">
              <Input
                placeholder="Release crew"
                value={groupName}
                onChange={(e) => setGroupName(e.target.value)}
              />
            </Field>
            <div className="flex flex-col gap-1.5">
              <Text size="meta" weight="medium">
                {`Bots (${pickedIds.length} selected)`}
              </Text>
              {ownedBots.map((item) => (
                <label key={item.botId} className="flex items-center gap-2 py-1">
                  <Checkbox
                    checked={pickedIds.includes(item.botId)}
                    onCheckedChange={() => togglePickedBot(item.botId)}
                  />
                  <BotIcon size={18} animated={false} seed={item.botId} />
                  <Text size="meta">{item.name}</Text>
                </label>
              ))}
            </div>
            {formError ? <FieldError message={formError} /> : null}
            <div className="flex items-center justify-between gap-2">
              <Button size="sm" variant="secondary" onClick={() => setCreating(false)}>
                Cancel
              </Button>
              <Button
                size="sm"
                variant="primary"
                disabled={busy}
                onClick={() => void handleCreateGroup()}
              >
                Create group
              </Button>
            </div>
          </Surface>
        ) : null}

        {groups.length === 0 ? (
          <Text size="meta" tone="muted">
            No Bot groups yet. Create one with 2 to 10 of your Bots.
          </Text>
        ) : (
          <>
            <OptionSelect
              aria-label="Bot group"
              value={activeGroup?.id ?? ""}
              options={groups.map((g) => ({ value: g.id, label: g.name }))}
              onValueChange={setActiveGroupId}
            />

            {activeGroup ? (
              <Surface tone="faint" edge="hairline" radius="xl" className="flex flex-col gap-3 p-3">
                <div className="flex items-center justify-between gap-2">
                  <div className="flex items-center gap-1.5">
                    <Users aria-hidden="true" />
                    <Text size="meta" weight="semibold">
                      {activeGroup.name}
                    </Text>
                  </div>
                  <Badge variant="outline">{`${activeGroup.bot_ids.length} Bots`}</Badge>
                </div>

                <div className="flex max-h-60 flex-col gap-2 overflow-y-auto">
                  {messages.length === 0 ? (
                    <Text size="caption" tone="muted">
                      Mention @Bot to direct a message to one Bot in this group.
                    </Text>
                  ) : (
                    messages.map((msg) => {
                      const senderName =
                        msg.sender_kind === "owner"
                          ? "You"
                          : botsById[msg.sender_bot_id]?.name || msg.sender_bot_id;
                      const targetName = msg.target_bot_id
                        ? botsById[msg.target_bot_id]?.name || msg.target_bot_id
                        : null;
                      return (
                        <Surface
                          key={msg.id}
                          tone="card"
                          radius="lg"
                          className="flex flex-col gap-1 p-2.5"
                        >
                          <div className="flex items-center justify-between gap-2">
                            <Text size="caption" weight="semibold">
                              {targetName ? `${senderName} to @${targetName}` : senderName}
                            </Text>
                            <div className="flex items-center gap-1">
                              {msg.taint_private ? (
                                <Badge variant="secondary">Private</Badge>
                              ) : null}
                              {msg.taint_outside ? <Badge tone="amber">From outside</Badge> : null}
                            </div>
                          </div>
                          <Text size="meta" wrap>
                            {msg.body}
                          </Text>
                        </Surface>
                      );
                    })
                  )}
                </div>

                <div className="flex flex-col gap-2">
                  <OptionSelect
                    aria-label="Target Bot in group"
                    value={targetBotId}
                    options={[
                      { value: ALL_BOTS_VALUE, label: "Detect @Bot from message" },
                      ...activeGroup.bot_ids.map((id) => ({
                        value: id,
                        label: `@${botsById[id]?.name || id}`,
                      })),
                    ]}
                    onValueChange={setTargetBotId}
                  />
                  <Textarea
                    rows={2}
                    placeholder="Write a message or @mention one Bot..."
                    value={draft}
                    onChange={(e) => setDraft(e.target.value)}
                  />
                  <div className="flex justify-end">
                    <Button
                      size="sm"
                      variant="primary"
                      disabled={busy || !draft.trim()}
                      onClick={() => void handleSend()}
                    >
                      Send
                    </Button>
                  </div>
                </div>
              </Surface>
            ) : null}
          </>
        )}
      </div>
    </ActivitySection>
  );
}
