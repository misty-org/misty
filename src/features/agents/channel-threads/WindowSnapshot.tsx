import type { RefObject } from "react";
import { useSnapshotKeys } from "./use_snapshot_keys";
import { Scan } from "lucide-react";
import { useCallback, useLayoutEffect, useRef, useState } from "react";
import { MenuItem, WindowSnapShotPicker } from "@misty/ui";
import { apiSessionInvalidEvent } from "@/api/client/session";
import {
  onSpaceWindowSwitch,
  useProfileWindowStore,
  useWorkspaceViewShown,
} from "@/features/app-windows";
import { useSnapShotsEnabled } from "@/features/settings/snap_shot";
import { useMistyDraftAttachments } from "@/features/agents/conversations/composer/draft_attachments";
import { createSnapShotSession } from "./window_snapshot";
import type { ThreadPlace } from "./thread_types";

type Session = ReturnType<typeof createSnapShotSession>;
interface Picker {
  owner: Session;
  options: { value: string; label: string }[];
  selected: string;
  preview?: string;
  busy?: "listing" | "capturing" | "attaching";
  error?: string;
}

export function useWindowSnapshot(input: {
  accountId: string;
  engine: string;
  agentName: string;
  place?: ThreadPlace;
  full: boolean;
  textareaRef: RefObject<HTMLTextAreaElement | null>;
}) {
  const enabled = useSnapShotsEnabled();
  const shown = useWorkspaceViewShown();
  const { place, accountId, engine } = input;
  const scope =
    enabled && shown && place
      ? JSON.stringify([
          accountId,
          engine,
          place.spaceId,
          place.projectId,
          place.channelId,
          place.threadId,
          place.agentId,
        ])
      : "";
  const [picker, setPicker] = useState<Picker>();
  const active = useRef<Session>(undefined);
  const locked = useRef(false);
  const close = useCallback(() => {
    active.current?.discard();
    active.current = undefined;
    locked.current = false;
    setPicker(undefined);
  }, []);
  useLayoutEffect(() => {
    close();
    return () => {
      active.current = undefined;
    };
  }, [scope, close]);
  const openPicker = !!picker;
  useLayoutEffect(() => {
    if (!openPicker) return;
    const space = onSpaceWindowSwitch(close);
    const profile = useProfileWindowStore.subscribe((next, before) => {
      if (next.windowId !== before.windowId || next.profile.id !== before.profile.id) close();
    });
    const account = useMistyDraftAttachments.subscribe((next, before) => {
      if (next.accountId !== before.accountId || next.generation !== before.generation) close();
    });
    window.addEventListener(apiSessionInvalidEvent, close);
    return () => {
      space();
      profile();
      account();
      window.removeEventListener(apiSessionInvalidEvent, close);
    };
  }, [openPicker, close]);

  const action = async (state: Picker, busy: NonNullable<Picker["busy"]>) => {
    const { owner, selected } = state;
    if (locked.current || owner !== active.current) return;
    locked.current = true;
    const next: Picker =
      busy === "listing"
        ? { owner, selected: "", options: [] }
        : { ...state, preview: busy === "attaching" ? state.preview : undefined, error: undefined };
    setPicker({ ...next, busy });
    try {
      if (busy === "listing") next.options = await owner.list();
      else if (busy === "capturing") next.preview = await owner.capture(selected);
      else {
        await owner.attach(selected);
        if (active.current === owner) close();
        return;
      }
    } catch (error) {
      next.preview = undefined;
      next.error =
        error instanceof Error
          ? error.message
          : "Couldn’t open a snapshot. Your draft is unchanged.";
    } finally {
      if (active.current === owner) locked.current = false;
    }
    if (active.current === owner) setPicker({ ...next, busy: undefined });
  };
  const open = () => {
    if (!scope || !place || active.current || input.full) return;
    const session: Session = createSnapShotSession(
      accountId,
      place,
      engine,
      () => active.current === session,
    );
    active.current = session;
    void action({ owner: session, selected: "", options: [] }, "listing");
  };
  useSnapshotKeys(input.textareaRef, input.full || openPicker ? "" : scope, open);
  return {
    item: scope ? (
      <MenuItem
        icon={Scan}
        label="Choose a window to capture"
        onSelect={open}
        disabled={input.full}
        reason={input.full ? "Remove an attachment first." : undefined}
      />
    ) : null,
    dialog:
      scope && picker ? (
        <WindowSnapShotPicker
          agentName={input.agentName}
          options={picker.options}
          selected={picker.selected}
          preview={picker.preview}
          busy={picker.busy}
          error={picker.error}
          onClose={close}
          onSelect={(selected) => {
            if (locked.current || active.current !== picker.owner) return;
            picker.owner.discard();
            setPicker({ owner: picker.owner, selected, options: picker.options });
          }}
          onList={() => void action(picker, "listing")}
          onPreview={() => void action(picker, "capturing")}
          onAttach={() => void action(picker, "attaching")}
        />
      ) : null,
  };
}
