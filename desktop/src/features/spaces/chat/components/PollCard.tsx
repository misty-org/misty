import { useEffect, useState } from "react";
import { BarChart3, Check, Lock, Trash2 } from "lucide-react";
import {
  Badge,
  Button,
  ConfirmDeleteDialog,
  Pressable,
  Surface,
  Text,
  notify,
} from "@misty-ui/desktop";
import type { SpacePoll } from "@misty/work/spaces/messageTypes";
import { spacesAPI } from "@/features/spaces/api/api";
import { useSpacesStore } from "@/features/spaces/list/useSpacesStore";
import { spaceCan } from "@/features/spaces/roles/useSpaceRoles";
import { FormattedMessageContent } from "./ChatMessageParts";

const endDateFmt = new Intl.DateTimeFormat(undefined, {
  month: "short",
  day: "numeric",
  hour: "numeric",
  minute: "2-digit",
});

export function PollCard({
  spaceId,
  poll,
  canVote,
  canManage,
}: {
  spaceId: string;
  poll: SpacePoll;
  canVote: boolean;
  canManage: boolean;
}) {
  const [livePoll, setLivePoll] = useState(poll);
  const [busy, setBusy] = useState(false);
  const [confirmDelete, setConfirmDelete] = useState(false);
  const space = useSpacesStore((state) => state.spaces.find((item) => item.id === spaceId));
  const effectiveCanManage = canManage || spaceCan(space, "polls.manage");

  useEffect(() => {
    setLivePoll(poll);
  }, [poll]);

  const closed =
    livePoll.closed ||
    Boolean(livePoll.closed_at) ||
    (Boolean(livePoll.ends_at) && new Date(livePoll.ends_at!).getTime() <= Date.now());

  const toggleOption = async (optionId: string) => {
    if (!canVote || closed || busy) return;
    const selected = livePoll.options.filter((opt) => opt.voted_by_me).map((opt) => opt.id);
    let nextIds: string[];
    if (livePoll.allow_multiple) {
      nextIds = selected.includes(optionId)
        ? selected.filter((id) => id !== optionId)
        : [...selected, optionId];
    } else {
      nextIds = selected.includes(optionId) ? [] : [optionId];
    }
    setBusy(true);
    try {
      const updated = await spacesAPI.votePoll(spaceId, livePoll.id, nextIds);
      setLivePoll(updated);
    } catch (error) {
      notify({
        message: error instanceof Error ? error.message : "Could not record your vote.",
        tone: "error",
      });
    } finally {
      setBusy(false);
    }
  };

  const closePoll = async () => {
    if (!effectiveCanManage || closed || busy) return;
    setBusy(true);
    try {
      const updated = await spacesAPI.closePoll(spaceId, livePoll.id);
      setLivePoll(updated);
      notify({ message: "Poll ended." });
    } catch (error) {
      notify({
        message: error instanceof Error ? error.message : "Could not end this poll.",
        tone: "error",
      });
    } finally {
      setBusy(false);
    }
  };

  const deletePoll = async () => {
    setConfirmDelete(false);
    setBusy(true);
    try {
      await spacesAPI.deletePoll(spaceId, livePoll.id);
      notify({ message: "Poll deleted." });
    } catch (error) {
      notify({
        message: error instanceof Error ? error.message : "Could not delete this poll.",
        tone: "error",
      });
    } finally {
      setBusy(false);
    }
  };

  return (
    <>
      <Surface
        tone="card"
        radius="md"
        className="mt-1 flex w-full max-w-lg flex-col gap-2.5 border border-edge-faint p-3"
      >
        <div className="flex items-start justify-between gap-2">
          <div className="flex min-w-0 flex-1 items-start gap-2">
            <BarChart3 className="mt-0.5 shrink-0" aria-hidden="true" />
            <div className="min-w-0 flex-1">
              <Text size="body" weight="semibold" tone="bright" wrap>
                <FormattedMessageContent
                  spans={[{ type: "text", text: livePoll.question }]}
                  spaceId={spaceId}
                />
              </Text>
            </div>
          </div>
          {closed ? <Badge variant="secondary">Ended</Badge> : null}
        </div>

        <Text size="caption" tone="muted">
          {livePoll.allow_multiple ? "Select one or more answers" : "Select one answer"}
        </Text>

        <div className="flex flex-col gap-1.5" role="group" aria-label="Poll options">
          {livePoll.options.map((opt) => {
            const pct =
              livePoll.total_votes > 0
                ? Math.round((opt.vote_count / livePoll.total_votes) * 100)
                : 0;
            const interactive = canVote && !closed && !busy;
            return (
              <Pressable
                key={opt.id}
                type="button"
                disabled={!interactive}
                aria-pressed={Boolean(opt.voted_by_me)}
                onClick={() => void toggleOption(opt.id)}
                className={
                  opt.voted_by_me
                    ? "relative overflow-hidden rounded-md border border-edge-strong bg-control-active/60 px-3 py-2 text-left"
                    : "relative overflow-hidden rounded-md border border-edge-faint bg-row-hover/50 px-3 py-2 text-left hover:bg-row-hover"
                }
              >
                <div
                  aria-hidden="true"
                  className="pointer-events-none absolute inset-y-0 left-0 bg-control-active/40 transition-all"
                  style={{ width: `${pct}%` }}
                />
                <div className="relative flex items-center justify-between gap-2">
                  <div className="flex min-w-0 flex-1 items-center gap-2">
                    <span className="flex size-4 shrink-0 items-center justify-center">
                      {opt.voted_by_me ? <Check aria-hidden="true" /> : null}
                    </span>
                    <div className="min-w-0 flex-1">
                      <Text size="meta" tone="bright" wrap>
                        <FormattedMessageContent
                          spans={[{ type: "text", text: opt.label }]}
                          spaceId={spaceId}
                        />
                      </Text>
                    </div>
                  </div>
                  <div className="flex shrink-0 items-center gap-2 tabular-nums">
                    <Text size="caption" tone="muted">
                      {opt.vote_count === 1 ? "1 vote" : `${opt.vote_count} votes`}
                    </Text>
                    <Text size="caption" weight="semibold" tone="bright">
                      {`${pct}%`}
                    </Text>
                  </div>
                </div>
              </Pressable>
            );
          })}
        </div>

        <div className="flex items-center justify-between gap-2 pt-0.5">
          <div className="flex items-center gap-2">
            <Text size="caption" tone="muted">
              {livePoll.voter_count === 1
                ? "1 person voted"
                : `${livePoll.voter_count} people voted`}
            </Text>
            {livePoll.ends_at && !closed ? (
              <Text size="caption" tone="muted">
                {`Ends ${endDateFmt.format(new Date(livePoll.ends_at))}`}
              </Text>
            ) : null}
          </div>
          {effectiveCanManage ? (
            <div className="flex items-center gap-1">
              {!closed ? (
                <Button
                  type="button"
                  variant="quiet"
                  icon={Lock}
                  disabled={busy}
                  onClick={() => void closePoll()}
                >
                  End poll
                </Button>
              ) : null}
              <Button
                type="button"
                variant="quiet"
                icon={Trash2}
                disabled={busy}
                onClick={() => setConfirmDelete(true)}
              >
                Delete
              </Button>
            </div>
          ) : null}
        </div>
      </Surface>

      <ConfirmDeleteDialog
        open={confirmDelete}
        onOpenChange={setConfirmDelete}
        title="Delete poll?"
        what="This removes the poll and all its votes from this channel."
        confirmLabel="Delete"
        onConfirm={() => void deletePoll()}
      />
    </>
  );
}
