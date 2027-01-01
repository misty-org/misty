import {
  chatInMachine,
  formatViewerNames,
  type BuildChatShareState,
  type SharedBuildChatChoice,
  type SharedBuildChatLevel,
} from "@misty/live/spaces/sharedBuildChats";
import { workingTogetherWarning } from "@misty/live/spaces/sharedBuildWork";
import {
  BottomSheet,
  Button,
  EmptyState,
  Notice,
  OptionRow,
  PaneLoading,
  RowGroup,
  SectionHeading,
  SwitchRow,
  Text,
} from "@misty-ui/mobile";
import { useEffect, useMemo, useState } from "react";
import { View } from "react-native";
import { Face } from "@/features/spaces/chats/Face";
import { me, useChats } from "@/state/chatStore";
import { reasonOf } from "@/state/reason";
import { useSharedBuildChats } from "@/state/sharedBuildChatsStore";
import { useSpaces } from "@/state/spaceStore";
import type { Conversation } from "@/state/types";
import { say } from "@/features/settings/notices/passing";
import { usePersonOf } from "@/shared/people";

const choicesOf = (share: BuildChatShareState | null): SharedBuildChatChoice[] =>
  share?.shared ? share.viewers.map(({ user_id, level }) => ({ user_id, level })) : [];

/**
 * Lets a Build conversation's owner share it with chosen people in one Space. In a chat that runs in its own computer
 * each of them can also be let in to work.
 * Changes save themselves immediately with Undo.
 */
export function ShareBuildChatSheet({
  open,
  conversation,
  onClose,
}: {
  open: boolean;
  conversation: Conversation;
  onClose: () => void;
}) {
  const records = useSpaces((state) => state.records);
  const currentSpaceId = useChats((state) => state.spaceId);
  const personOf = usePersonOf();
  const { loadShare, setShare, handOver } = useSharedBuildChats.getState();

  const spaceList = useMemo(() => Object.values(records ?? {}).map((rec) => rec.space), [records]);

  const [share, setShareState] = useState<BuildChatShareState | null>(null);
  const [pickedSpaceId, setPickedSpaceId] = useState("");
  const [loading, setLoading] = useState(false);
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState<string>();
  const [inMachine, setInMachine] = useState(false);
  const host = conversation.device_id;

  useEffect(() => {
    if (!open) return;
    let active = true;
    void chatInMachine(conversation.id, host).then(
      (yes) => active && setInMachine(yes),
      () => active && setInMachine(false),
    );
    return () => {
      active = false;
    };
  }, [conversation.id, host, open]);

  useEffect(() => {
    if (!open) return;
    let active = true;
    setLoading(true);
    setProblem(undefined);
    void loadShare(conversation.id)
      .then((loaded) => {
        if (!active) return;
        setShareState(loaded);
        setPickedSpaceId(loaded.space_id || currentSpaceId || spaceList[0]?.id || "");
      })
      .catch((reason) => {
        if (active) setProblem(reasonOf(reason));
      })
      .finally(() => {
        if (active) setLoading(false);
      });
    return () => {
      active = false;
    };
  }, [conversation.id, currentSpaceId, loadShare, open, spaceList]);

  const effectiveSpaceId =
    pickedSpaceId && spaceList.some((s) => s.id === pickedSpaceId)
      ? pickedSpaceId
      : (spaceList[0]?.id ?? "");

  const members = useMemo(
    () =>
      (effectiveSpaceId ? (records?.[effectiveSpaceId]?.members ?? []) : []).filter(
        (member) => member.user_id !== me,
      ),
    [effectiveSpaceId, records],
  );

  const selectedIds = useMemo(() => {
    if (!share?.shared || share.space_id !== effectiveSpaceId)
      return new Map<string, SharedBuildChatLevel>();
    return new Map(share.viewers.map((v) => [v.user_id, v.level]));
  }, [effectiveSpaceId, share]);

  const setLevel = async (
    memberUserId: string,
    memberName: string,
    level?: SharedBuildChatLevel,
  ) => {
    if (!effectiveSpaceId || busy) return;
    const prevSpaceId = share?.space_id ?? effectiveSpaceId;
    const before = choicesOf(share);
    const kept = (share?.space_id === effectiveSpaceId ? before : []).filter(
      (person) => person.user_id !== memberUserId,
    );
    const next = level ? [...kept, { user_id: memberUserId, level }] : kept;

    setBusy(true);
    setProblem(undefined);
    const noticeId = `share-build-chat:${conversation.id}`;
    try {
      setShareState(await setShare(conversation.id, host, effectiveSpaceId, next));
      const title = conversation.title || "this chat";
      const message =
        level === "work"
          ? `${memberName} can work in “${title}”`
          : level === "read"
            ? `${memberName} can read “${title}”`
            : next.length === 0
              ? `Stopped sharing “${title}”`
              : `Removed ${memberName} from “${title}”`;
      say({
        id: noticeId,
        message,
        action: {
          label: "Undo",
          onPress: () =>
            void setShare(conversation.id, host, prevSpaceId, before)
              .then(setShareState)
              .catch((reason: unknown) =>
                say({ id: noticeId, tone: "error", message: reasonOf(reason) }),
              ),
        },
      });
    } catch (reason) {
      setProblem(reasonOf(reason));
    } finally {
      setBusy(false);
    }
  };

  const setHanded = async (memberUserId: string, on: boolean) => {
    if (busy) return;
    setBusy(true);
    setProblem(undefined);
    try {
      setShareState(await handOver(conversation.id, memberUserId, on));
    } catch (reason) {
      setProblem(reasonOf(reason));
    } finally {
      setBusy(false);
    }
  };

  const handleStopSharing = async () => {
    if (!share?.shared || busy) return;
    const prevSpaceId = share.space_id ?? effectiveSpaceId;
    const before = choicesOf(share);
    setBusy(true);
    setProblem(undefined);
    const noticeId = `share-build-chat:${conversation.id}`;
    try {
      setShareState(await setShare(conversation.id, host, "", []));
      say({
        id: noticeId,
        message: `Stopped sharing “${conversation.title || "this chat"}”`,
        action: {
          label: "Undo",
          onPress: () =>
            void setShare(conversation.id, host, prevSpaceId, before)
              .then(setShareState)
              .catch((reason: unknown) =>
                say({ id: noticeId, tone: "error", message: reasonOf(reason) }),
              ),
        },
      });
    } catch (reason) {
      setProblem(reasonOf(reason));
    } finally {
      setBusy(false);
    }
  };

  const switchingSpaces = Boolean(
    share?.shared && share.space_id && share.space_id !== effectiveSpaceId,
  );

  return (
    <BottomSheet
      full
      open={open}
      onClose={busy ? () => {} : onClose}
      title="Share chat"
      footer={
        <View className="gap-2 px-3 pt-2">
          {share?.shared ? (
            <Button
              size="lg"
              variant="danger"
              label="Stop sharing"
              disabled={busy}
              onPress={() => void handleStopSharing()}
            />
          ) : null}
          <Button size="lg" variant="primary" label="Done" disabled={busy} onPress={onClose} />
        </View>
      }
    >
      <View className="gap-4 pb-4">
        <View className="mx-3 gap-1 rounded-xl border-[0.5px] border-charcoal-border-strong bg-charcoal-hover p-3">
          <Text size="control" weight="medium">
            Before you share
          </Text>
          <Text size="meta" tone="muted">
            Earlier messages in this chat are included, cleaned of local paths, outside file names,
            and known secrets.
          </Text>
          <Text size="meta" tone="muted">
            {inMachine
              ? `People who can read can also copy it into their own agent. If you let someone work here: ${workingTogetherWarning.join(" ")}`
              : "Viewers can only read and copy it into their own agent — they cannot write, answer, approve, steer, or stop it. Letting someone work in a chat needs one with its own computer."}
          </Text>
          <Text size="meta" tone="muted">
            You can stop sharing at any time. Copies viewers already made stay in their own account.
          </Text>
        </View>

        {problem ? <Notice tone="error" message={problem} className="mx-3" /> : null}

        {loading ? (
          <View className="py-8">
            <PaneLoading label="Loading share settings" />
          </View>
        ) : spaceList.length === 0 ? (
          <EmptyState
            title="No Spaces yet"
            line="Join or create a Space to share a Build chat with teammates."
          />
        ) : (
          <>
            <View className="gap-1">
              <SectionHeading title="Space" />
              <RowGroup note="All viewers must belong to the same Space.">
                {spaceList.map((space) => (
                  <OptionRow
                    key={space.id}
                    label={space.name}
                    selected={space.id === effectiveSpaceId}
                    disabled={busy}
                    onPress={() => {
                      setPickedSpaceId(space.id);
                      setProblem(undefined);
                    }}
                  />
                ))}
              </RowGroup>
            </View>

            {switchingSpaces ? (
              <Text size="meta" tone="muted" className="px-4">
                Currently shared with {formatViewerNames(share?.viewers ?? [])} in{" "}
                {share?.space_name || "another Space"}. Turning on someone here moves sharing to
                this Space.
              </Text>
            ) : null}

            <View className="gap-1">
              <SectionHeading title="People" count={selectedIds.size || undefined} />
              {members.length === 0 ? (
                <Text size="meta" tone="muted" className="px-4">
                  No other people are in this Space yet.
                </Text>
              ) : (
                <RowGroup note="Changes save right away.">
                  {members.map((member) => {
                    const level = selectedIds.get(member.user_id);
                    const person = personOf(member.user_id);
                    const displayName = person.name !== "Someone" ? person.name : member.name;
                    return (
                      <View key={member.user_id}>
                        <SwitchRow
                          face={<Face person={person} size="sm" />}
                          label={displayName}
                          line={level ? "Can view & copy" : undefined}
                          on={Boolean(level)}
                          disabled={busy}
                          onChange={(on) =>
                            void setLevel(member.user_id, displayName, on ? "read" : undefined)
                          }
                        />
                        {level ? (
                          <SwitchRow
                            label={`Hand over to ${displayName}`}
                            line="They carry on in a copy of their own"
                            on={Boolean(
                              share?.viewers.some((v) => v.user_id === member.user_id && v.handed),
                            )}
                            disabled={busy}
                            onChange={(on) => void setHanded(member.user_id, on)}
                          />
                        ) : null}
                        {level && (inMachine || level === "work") ? (
                          <SwitchRow
                            label={`Let ${displayName} work here`}
                            line="Uses your agent account and limits"
                            on={level === "work"}
                            disabled={busy}
                            onChange={(on) =>
                              void setLevel(member.user_id, displayName, on ? "work" : "read")
                            }
                          />
                        ) : null}
                      </View>
                    );
                  })}
                </RowGroup>
              )}
            </View>
          </>
        )}
      </View>
    </BottomSheet>
  );
}
