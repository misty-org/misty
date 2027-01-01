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
} from "@misty-ui/desktop";
import { useAuth } from "@features/account";
import { useCurrentDeviceId } from "@features/account/remoteDevices";
import { loadSpaceMembers, useSpacesStore, useWindowSpace } from "@features/spaces";
import { errorText } from "@shared/lib/format";
import { formatViewerNames, type BuildChatShareState } from "@misty/live/spaces/sharedBuildChats";
import type { BuildThread } from "@features/build/buildThreads";
import { SharedFace } from "./SharedFaces";
import {
  ensureBuildChatUploadedForShare,
  handOverBuildChat,
  loadBuildChatShareState,
  saveBuildChatShareState,
  stopBuildChatShare,
} from "./sharedBuildChatStore";

export interface ShareBuildChatDialogProps {
  open: boolean;
  onOpenChange(open: boolean): void;
  account: string;
  thread: BuildThread;
}

const viewerIdsOf = (share: BuildChatShareState | null): string[] =>
  share?.shared ? share.viewers.map((viewer) => viewer.user_id) : [];

/**
 * Lets a Build chat's owner share it, to read only, with chosen people in one Space. Changes save immediately with Undo.
 * Bot, helper, and page chats never open this dialog.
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

  const selectedInSpace = useMemo(
    () => new Set(share?.space_id === effectiveSpaceId ? viewerIdsOf(share) : []),
    [effectiveSpaceId, share],
  );

  const applyViewers = async (
    targetSpaceId: string,
    next: string[],
    undo: { spaceId: string; viewerIds: string[]; message: string },
  ) => {
    if (busy) return;
    setBusy(true);
    setError("");
    try {
      if (next.length > 0) {
        await ensureBuildChatUploadedForShare(account, thread, deviceId);
      }
      setShare(await saveBuildChatShareState(thread.id, targetSpaceId, next));
      notify({
        message: undo.message,
        action: {
          label: "Undo",
          onSelect: () =>
            void saveBuildChatShareState(thread.id, undo.spaceId, undo.viewerIds)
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

  const setShared = (memberUserId: string, memberName: string, shared: boolean) => {
    if (!effectiveSpaceId || busy) return;
    const kept = [...selectedInSpace].filter((id) => id !== memberUserId);
    const next = shared ? [...kept, memberUserId] : kept;
    const message = shared
      ? `${memberName} can read “${thread.title}”`
      : next.length === 0
        ? `Stopped sharing “${thread.title}”`
        : `Removed ${memberName} from “${thread.title}”`;
    void applyViewers(effectiveSpaceId, next, {
      spaceId: share?.space_id ?? effectiveSpaceId,
      viewerIds: viewerIdsOf(share),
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
    const before = viewerIdsOf(share);
    setBusy(true);
    setError("");
    try {
      setShare(await stopBuildChatShare(thread.id));
      notify({
        message: `Stopped sharing “${thread.title}”`,
        action: {
          label: "Undo",
          onSelect: () =>
            void saveBuildChatShareState(thread.id, prevSpaceId, before)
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
            Share “{thread.title}” view-only with chosen people in one Space.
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
              Viewers can only read and copy it into their own agent — they cannot write, answer,
              approve, steer, or stop it.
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
                    const shared = selectedInSpace.has(member.user_id);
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
                          shared && handed
                            ? "You handed it over. They carry on in a copy of their own."
                            : undefined
                        }
                      >
                        {shared ? (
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
                          value={shared ? "read" : "none"}
                          disabled={busy}
                          options={[
                            { value: "none", label: "Not shared" },
                            { value: "read", label: "Can read" },
                          ]}
                          onValueChange={(next) => {
                            if ((next === "read") !== shared)
                              setShared(member.user_id, member.name, next === "read");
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
