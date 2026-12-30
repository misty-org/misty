import { useEffect, useMemo, useState } from "react";
import {
  Button,
  Dialog,
  DialogBody,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  EmptyState,
  Field,
  FieldError,
  OptionSelect,
  PaneLoading,
  SettingsRow,
  SettingsSection,
  Surface,
  Text,
  notify,
} from "@misty/ui";
import { useAuth } from "@/features/account";
import { useCurrentDeviceId } from "@/features/account/remote_devices";
import { loadSpaceMembers, useSpacesStore, useWindowSpace } from "@/features/spaces";
import { errorText } from "@/shared/lib/format";
import {
  chatInMachine,
  formatViewerNames,
  type BuildChatShareState,
  type SharedBuildChatChoice,
  type SharedBuildChatLevel,
} from "@misty/work/spaces/shared_build_chats";
import { workingTogetherWarning } from "@misty/work/spaces/shared_build_work";
import { hostOfChat } from "./shared_build_work_store";
import type { BuildThread } from "@/desktop/shell/DesktopLayout/build-page/build_threads";
import { SharedFace } from "./SharedFaces";
import {
  ensureBuildChatUploadedForShare,
  handOverBuildChat,
  loadBuildChatShareState,
  saveBuildChatShareState,
  stopBuildChatShare,
} from "./shared_build_chat_store";

export interface ShareBuildChatDialogProps {
  open: boolean;
  onOpenChange(open: boolean): void;
  account: string;
  thread: BuildThread;
}

const choicesOf = (share: BuildChatShareState | null): SharedBuildChatChoice[] =>
  share?.shared ? share.viewers.map(({ user_id, level }) => ({ user_id, level })) : [];

/**
 * Lets a Build chat's owner share it with chosen people in one Space. In a chat with its own computer each of them can
 * be let in to work. Changes save immediately with Undo. Bot, helper, and page chats never open this dialog.
 */
export function ShareBuildChatDialog({
  open,
  onOpenChange,
  account,
  thread,
}: ShareBuildChatDialogProps) {
  const userId = useAuth().user?.id ?? "";
  const deviceId = useCurrentDeviceId();
  const spaces = useSpacesStore((state) => state.spaces);
  const membersBySpace = useSpacesStore((state) => state.membersBySpace);
  const windowSpace = useWindowSpace();

  const [share, setShare] = useState<BuildChatShareState | null>(null);
  const [pickedSpaceId, setPickedSpaceId] = useState("");
  const [loading, setLoading] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [inMachine, setInMachine] = useState(false);
  /** Who the owner wants to let in to work, while they read what that means. */
  const [asking, setAsking] = useState<{ id: string; name: string } | null>(null);
  const host = hostOfChat(thread, deviceId);

  useEffect(() => {
    if (!open) return;
    let active = true;
    void chatInMachine(thread.id, host).then(
      (yes) => active && setInMachine(yes),
      () => active && setInMachine(false),
    );
    return () => {
      active = false;
    };
  }, [host, open, thread.id]);

  useEffect(() => {
    if (!open) return;
    let active = true;
    setLoading(true);
    setError("");
    void loadBuildChatShareState(thread.id)
      .then((loaded) => {
        if (!active) return;
        const current = loaded ?? { session_id: thread.id, shared: false, viewers: [] };
        setShare(current);
        setPickedSpaceId(current.space_id || windowSpace?.id || spaces[0]?.id || "");
      })
      .catch((cause) => {
        if (active) setError(errorText(cause));
      })
      .finally(() => {
        if (active) setLoading(false);
      });
    return () => {
      active = false;
    };
  }, [open, spaces, thread.id, windowSpace?.id]);

  const effectiveSpaceId =
    pickedSpaceId && spaces.some((s) => s.id === pickedSpaceId)
      ? pickedSpaceId
      : (spaces[0]?.id ?? "");

  useEffect(() => {
    if (!open || !effectiveSpaceId) return;
    if (!membersBySpace[effectiveSpaceId]) {
      void loadSpaceMembers(effectiveSpaceId).catch(() => undefined);
    }
  }, [effectiveSpaceId, membersBySpace, open]);

  const members = useMemo(
    () => (membersBySpace[effectiveSpaceId] ?? []).filter((member) => member.user_id !== userId),
    [effectiveSpaceId, membersBySpace, userId],
  );

  const selectedInSpace = useMemo(() => {
    if (!share?.shared || share.space_id !== effectiveSpaceId) {
      return new Map<string, SharedBuildChatLevel>();
    }
    return new Map(share.viewers.map((v) => [v.user_id, v.level]));
  }, [effectiveSpaceId, share]);

  const applyViewers = async (
    targetSpaceId: string,
    next: SharedBuildChatChoice[],
    undo: { spaceId: string; people: SharedBuildChatChoice[]; message: string },
  ) => {
    if (busy) return;
    setBusy(true);
    setError("");
    try {
      if (next.length > 0) {
        await ensureBuildChatUploadedForShare(account, thread, deviceId);
      }
      setShare(await saveBuildChatShareState(thread.id, targetSpaceId, next, host));
      notify({
        message: undo.message,
        action: {
          label: "Undo",
          onSelect: () =>
            void saveBuildChatShareState(thread.id, undo.spaceId, undo.people, host)
              .then(setShare)
              .catch((cause) => notify({ tone: "error", message: errorText(cause) })),
        },
      });
    } catch (cause) {
      setError(errorText(cause));
    } finally {
      setBusy(false);
    }
  };

  const setLevel = (
    memberUserId: string,
    memberName: string,
    level: "none" | SharedBuildChatLevel,
  ) => {
    if (!effectiveSpaceId || busy) return;
    const before = choicesOf(share);
    const kept = (share?.space_id === effectiveSpaceId ? before : []).filter(
      (person) => person.user_id !== memberUserId,
    );
    const next = level === "none" ? kept : [...kept, { user_id: memberUserId, level }];
    const message =
      level === "work"
        ? `${memberName} can work in “${thread.title}”`
        : level === "read"
          ? `${memberName} can read “${thread.title}”`
          : next.length === 0
            ? `Stopped sharing “${thread.title}”`
            : `Removed ${memberName} from “${thread.title}”`;
    void applyViewers(effectiveSpaceId, next, {
      spaceId: share?.space_id ?? effectiveSpaceId,
      people: before,
      message,
    });
  };

  const handOver = async (memberUserId: string, memberName: string, on: boolean) => {
    if (busy) return;
    setBusy(true);
    setError("");
    try {
      setShare(await handOverBuildChat(thread.id, memberUserId, on));
      notify({
        message: on
          ? `Handed “${thread.title}” to ${memberName}`
          : `${memberName} no longer has to take it over`,
        action: {
          label: "Undo",
          onSelect: () =>
            void handOverBuildChat(thread.id, memberUserId, !on)
              .then(setShare)
              .catch((cause) => notify({ tone: "error", message: errorText(cause) })),
        },
      });
    } catch (cause) {
      setError(errorText(cause));
    } finally {
      setBusy(false);
    }
  };

  const handleStopSharing = async () => {
    if (!share?.shared || busy) return;
    const prevSpaceId = share.space_id ?? effectiveSpaceId;
    const before = choicesOf(share);
    setBusy(true);
    setError("");
    try {
      setShare(await stopBuildChatShare(thread.id, host));
      notify({
        message: `Stopped sharing “${thread.title}”`,
        action: {
          label: "Undo",
          onSelect: () =>
            void saveBuildChatShareState(thread.id, prevSpaceId, before, host)
              .then(setShare)
              .catch((cause) => notify({ tone: "error", message: errorText(cause) })),
        },
      });
    } catch (cause) {
      setError(errorText(cause));
    } finally {
      setBusy(false);
    }
  };

  const switchingSpaces = Boolean(
    share?.shared && share.space_id && share.space_id !== effectiveSpaceId,
  );

  return (
    <Dialog open={open} onOpenChange={(next) => !busy && onOpenChange(next)}>
      <DialogContent size="md" layout="scroll">
        <DialogHeader>
          <DialogTitle>Share chat</DialogTitle>
          <DialogDescription>
            {inMachine
              ? `Let chosen people of one Space read “${thread.title}” or work in it.`
              : `Share “${thread.title}” view-only with chosen people in one Space.`}
          </DialogDescription>
        </DialogHeader>
        <DialogBody className="grid content-start gap-4">
          <Surface tone="card" edge="hairline" radius="md" className="grid gap-1.5 p-3">
            <Text size="control" weight="medium">
              Before you share
            </Text>
            <Text size="meta" tone="muted" wrap>
              Earlier messages in this chat are included, cleaned of local paths, outside file
              names, and known secrets.
            </Text>
            <Text size="meta" tone="muted" wrap>
              {inMachine
                ? "People who can read can also copy it into their own agent and open its previews. They can’t write, approve, steer or stop. Whoever you let in to work can, inside this chat’s own computer."
                : "Viewers can only read and copy it into their own agent — they cannot write, answer, approve, steer, or stop it. Letting someone work in a chat needs one with its own computer."}
            </Text>
            <Text size="meta" tone="muted" wrap>
              You can stop sharing at any time. Copies viewers already made stay in their own
              account.
            </Text>
          </Surface>

          {loading ? (
            <PaneLoading inline label="Loading share settings" />
          ) : spaces.length === 0 ? (
            <EmptyState
              title="No Spaces yet"
              line="Join or create a Space to share a Build chat with teammates."
            />
          ) : (
            <>
              <Field label="Space" hint="All viewers must belong to the same Space.">
                <OptionSelect
                  aria-label="Space"
                  value={effectiveSpaceId}
                  disabled={busy}
                  options={spaces.map((space) => ({ value: space.id, label: space.name }))}
                  onValueChange={(nextSpaceId) => {
                    setPickedSpaceId(nextSpaceId);
                    setError("");
                  }}
                />
              </Field>

              {switchingSpaces ? (
                <Text size="meta" tone="muted" wrap>
                  Currently shared with {formatViewerNames(share?.viewers ?? [])} in{" "}
                  {share?.space_name || "another Space"}. Turning on someone here moves sharing to
                  this Space.
                </Text>
              ) : null}

              <SettingsSection title="People" description="Changes save right away.">
                {!membersBySpace[effectiveSpaceId] ? (
                  <PaneLoading inline label="Loading members" />
                ) : members.length === 0 ? (
                  <Text size="meta" tone="muted" wrap className="px-2 py-2">
                    No other people are in this Space yet.
                  </Text>
                ) : (
                  members.map((member) => {
                    const level = selectedInSpace.get(member.user_id) ?? "none";
                    const handed = share?.viewers.some(
                      (v) => v.user_id === member.user_id && v.handed,
                    );
                    return (
                      <SettingsRow
                        key={member.user_id}
                        leading={
                          <SharedFace
                            spaceId={effectiveSpaceId}
                            userId={member.user_id}
                            size="sm"
                          />
                        }
                        label={member.name}
                        description={
                          asking?.id === member.user_id
                            ? workingTogetherWarning.join(" ")
                            : level !== "none" && handed
                              ? "You handed it over. They carry on in a copy of their own."
                              : undefined
                        }
                      >
                        {asking?.id === member.user_id ? (
                          <Button
                            size="sm"
                            variant="primary"
                            disabled={busy}
                            onClick={() => {
                              setAsking(null);
                              setLevel(member.user_id, member.name, "work");
                            }}
                          >
                            Let {member.name} work here
                          </Button>
                        ) : level !== "none" ? (
                          <Button
                            size="sm"
                            variant="quiet"
                            disabled={busy}
                            onClick={() => void handOver(member.user_id, member.name, !handed)}
                          >
                            {handed ? "Take back" : "Hand over"}
                          </Button>
                        ) : null}
                        <OptionSelect
                          aria-label={`What ${member.name} can do`}
                          value={asking?.id === member.user_id ? "work" : level}
                          disabled={busy}
                          options={[
                            { value: "none", label: "Not shared" },
                            { value: "read", label: "Can read" },
                            ...(inMachine || level === "work"
                              ? [{ value: "work", label: "Can work in it" }]
                              : []),
                          ]}
                          onValueChange={(next) => {
                            if (next === "work") {
                              if (level !== "work")
                                setAsking({ id: member.user_id, name: member.name });
                              return;
                            }
                            setAsking(null);
                            if (next !== level) {
                              setLevel(
                                member.user_id,
                                member.name,
                                next === "read" ? "read" : "none",
                              );
                            }
                          }}
                        />
                      </SettingsRow>
                    );
                  })
                )}
              </SettingsSection>
            </>
          )}

          {error ? <FieldError message={error} /> : null}
        </DialogBody>
        <DialogFooter
          start={
            share?.shared ? (
              <Button variant="danger" disabled={busy} onClick={() => void handleStopSharing()}>
                Stop sharing
              </Button>
            ) : undefined
          }
        >
          <Button variant="primary" disabled={busy} onClick={() => onOpenChange(false)}>
            Done
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
