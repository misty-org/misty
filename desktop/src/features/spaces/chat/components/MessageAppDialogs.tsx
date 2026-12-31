import { useEffect, useState } from "react";
import { Bot } from "lucide-react";
import {
  Button,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  Field,
  Input,
  ListRow,
  OptionSelect,
  PaneLoading,
  Text,
  notify,
} from "@misty-ui/desktop";
import { createSpaceBotMention } from "@misty/work/bots/botsApi";
import type { SpaceTeam } from "@misty/work/tasks/taskTypes";
import type { SpaceMessage } from "@/features/spaces/api/dto/entities";
import { spaceRequest } from "@/features/spaces/api/api";
import { tasksAPI } from "@/features/spaces/tasks/tasksApi";
import { spaceTasksPath } from "@/features/spaces/tasks/tasksRoute";
import { conversationPath, spaceChatPath } from "@/features/spaces/chat/chatRoute";
import { useMentionableAgents } from "@/features/spaces/chat/ownAgents";
import { requestOpenRoute } from "@/shared/lib/openRoute";

export function MakeTaskFromMessageDialog({
  spaceId,
  message,
  open,
  onOpenChange,
}: {
  spaceId: string;
  message: SpaceMessage;
  open: boolean;
  onOpenChange: (open: boolean) => void;
}) {
  const [teams, setTeams] = useState<SpaceTeam[] | null>(null);
  const [teamId, setTeamId] = useState("");
  const [title, setTitle] = useState("");
  const [saving, setSaving] = useState(false);

  useEffect(() => {
    if (!open) return;
    setTitle(`Follow up on message from ${message.sender_name}`.slice(0, 120));
    let active = true;
    void tasksAPI
      .teams(spaceId)
      .then((res) => {
        if (!active) return;
        const activeTeams = res.teams ?? [];
        setTeams(activeTeams);
        setTeamId((prev) => prev || activeTeams[0]?.id || "");
      })
      .catch(() => {
        if (active) setTeams([]);
      });
    return () => {
      active = false;
    };
  }, [open, spaceId, message.sender_name]);

  const handleCreate = async () => {
    const cleanTitle = title.trim();
    if (!cleanTitle || !teamId || saving) return;
    setSaving(true);
    try {
      // Keep only a link back to the message; never copy chat text into the task.
      const base = message.conversation_id
        ? conversationPath(spaceId, { id: message.conversation_id })
        : spaceChatPath(spaceId);
      const messageRoute = `${base}${base.includes("?") ? "&" : "?"}message=${encodeURIComponent(message.id)}`;
      const created = await tasksAPI.createTask(spaceId, {
        team_id: teamId,
        title: cleanTitle,
      });
      await tasksAPI
        .addLink(spaceId, created.id, `misty://route${messageRoute}`, "Source message")
        .catch(() => undefined);
      onOpenChange(false);
      notify({
        message: `Created task ${created.key}.`,
        action: {
          label: "Open",
          onSelect: () => {
            const params = new URLSearchParams({ task: created.id });
            requestOpenRoute(spaceTasksPath(spaceId, params));
          },
        },
      });
    } catch (error) {
      notify({
        message: error instanceof Error ? error.message : "Could not create task.",
        tone: "error",
      });
    } finally {
      setSaving(false);
    }
  };

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent size="sm">
        <DialogHeader>
          <DialogTitle>Make a task</DialogTitle>
        </DialogHeader>
        <DialogBody className="flex flex-col gap-3">
          {teams === null ? (
            <PaneLoading label="Loading teams" inline />
          ) : teams.length === 0 ? (
            <Text size="meta" tone="muted" wrap>
              Create a team in Tasks before making tasks in this Space.
            </Text>
          ) : (
            <>
              <Field label="Title">
                <Input
                  autoFocus
                  value={title}
                  onChange={(event) => setTitle(event.target.value)}
                  maxLength={200}
                  placeholder="Describe the task"
                />
              </Field>
              {teams.length > 1 ? (
                <Field label="Team">
                  <OptionSelect
                    value={teamId}
                    onValueChange={setTeamId}
                    options={teams.map((team) => ({ value: team.id, label: team.name }))}
                  />
                </Field>
              ) : null}
              <Text size="caption" tone="muted" wrap>
                A link back to this message will be attached to the task without copying the chat.
              </Text>
            </>
          )}
        </DialogBody>
        <DialogFooter>
          <Button type="button" variant="quiet" onClick={() => onOpenChange(false)}>
            Cancel
          </Button>
          <Button
            type="button"
            variant="primary"
            disabled={!title.trim() || !teamId || saving || !teams || teams.length === 0}
            onClick={() => void handleCreate()}
          >
            Create task
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

export function HandToBotDialog({
  spaceId,
  message,
  currentUserId,
  open,
  onOpenChange,
}: {
  spaceId: string;
  message: SpaceMessage;
  currentUserId?: string;
  open: boolean;
  onOpenChange: (open: boolean) => void;
}) {
  const bots = useMentionableAgents(currentUserId, spaceId);
  const [sendingId, setSendingId] = useState("");

  const handOff = async (botId: string, botName: string) => {
    if (sendingId) return;
    setSendingId(botId);
    try {
      await createSpaceBotMention(spaceRequest, {
        spaceId,
        messageId: message.id,
        botId,
        conversationId: message.conversation_id,
      });
      onOpenChange(false);
      notify({
        message: `Sent to ${botName}. Review its draft before posting to this channel.`,
      });
    } catch (error) {
      notify({
        message: error instanceof Error ? error.message : `Could not hand message to ${botName}.`,
        tone: "error",
      });
    } finally {
      setSendingId("");
    }
  };

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent size="sm">
        <DialogHeader>
          <DialogTitle>Send to your Bot</DialogTitle>
        </DialogHeader>
        <DialogBody className="flex flex-col gap-2">
          <Text size="meta" tone="muted" wrap>
            Only your own Bots appear here. Any reply stays a private draft until you approve it.
          </Text>
          {bots.length === 0 ? (
            <Text size="meta" tone="muted" wrap>
              You have no active Bots yet. Create one under Build to hand messages to it.
            </Text>
          ) : (
            <div className="flex flex-col gap-1">
              {bots.map((bot) => (
                <ListRow
                  key={bot.agent_id}
                  leading={<Bot aria-hidden="true" />}
                  label={bot.agent_name}
                  description={bot.detail}
                  onOpen={() => void handOff(bot.agent_id, bot.agent_name)}
                  trailing={
                    <Button
                      type="button"
                      variant="secondary"
                      disabled={Boolean(sendingId)}
                      onClick={() => void handOff(bot.agent_id, bot.agent_name)}
                    >
                      {sendingId === bot.agent_id ? "Sending" : "Send"}
                    </Button>
                  }
                />
              ))}
            </div>
          )}
        </DialogBody>
        <DialogFooter>
          <Button type="button" variant="quiet" onClick={() => onOpenChange(false)}>
            Close
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
