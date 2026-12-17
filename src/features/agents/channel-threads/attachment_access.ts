// Adapted from T3 Code's useComposerAttachmentIntake (3230a8a3,
// MIT © 2026 T3 Tools Inc.). Check the destination before the file picker
// opens and again against the reserved draft, before preparation finishes.
import type { useChannelDevicesStore } from "./channel_hosting";

type Devices = Pick<
  ReturnType<typeof useChannelDevicesStore.getState>,
  "pickedByChannel" | "byChannel" | "localDeviceId"
>;

export function selectedOtherDevice(devices: Devices, channelId: string) {
  const selected =
    devices.pickedByChannel[channelId] || devices.byChannel[channelId]?.default_device_id;
  return !!selected && selected !== devices.localDeviceId;
}

export function supportsFileReview(engine: string) {
  return engine === "claude" || engine === "codex";
}

export const localDeviceRequired = "Select this Mac in the device picker to run with local files.";

export interface AttachmentAccess {
  menu: string;
  blocked?: string;
  review?: string;
}

// This describes the current composer. PrivateFileReview still verifies the
// actual agent, CLI capabilities, device, scope and draft before a run.
export function attachmentAccess(input: {
  privateChannel: boolean;
  canReview: boolean;
  engine: string;
  otherDevice: boolean;
  browserAttached: boolean;
}): AttachmentAccess {
  if (!input.privateChannel)
    return {
      menu: "Shared threads send text only. Files stay on this Mac.",
      blocked:
        "Shared threads send text only. Remove files to send here, or attach them in a private Claude Code or Codex chat on this Mac for review.",
    };
  const blocked = !input.canReview
    ? "Wait until this private thread is idle to review files on this Mac."
    : input.engine && !supportsFileReview(input.engine)
      ? "To review files, use a private Claude Code or Codex chat on this Mac."
      : input.otherDevice
        ? localDeviceRequired
        : input.browserAttached
          ? "Detach the browser before reviewing files on this Mac."
          : undefined;
  if (blocked) return { menu: blocked, blocked };
  return {
    menu: "Files require a separate private run with Claude Code or Codex on this Mac.",
    review:
      "Review files in a separate session on this Mac. Nothing runs until you approve. Results stay private.",
  };
}
