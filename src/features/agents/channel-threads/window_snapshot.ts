// T3 Code SnapShotCoordinator at 3230a8a3. MIT © 2026 T3 Tools Inc.
// A snapshot stays in memory until explicit attachment. Never follow the
// active route, create a thread, capture an inferred window or request AX text.
import { invoke } from "@/native/invoke";
import { currentWindowId } from "@/features/app-windows";
import { playCaptureCue, snapShotsEnabled } from "@/features/settings/snap_shot";
import {
  assertDraftOwner,
  currentDraftOwner,
} from "@/features/agents/conversations/ask/draft_records";
import { verifyLocalAgentTarget } from "@/features/agents/conversations/ask/local_agent_draft";
import {
  updateMistyDraftAttachments,
  useMistyDraftAttachments,
} from "@/features/agents/conversations/composer/draft_attachments";
import {
  deleteMistyImage,
  uploadMistyImage,
} from "@/features/agents/conversations/composer/misty_image_attachments";
import {
  maxMistyDraftAttachments,
  maxMistyImageBytes,
} from "@/features/agents/conversations/composer/misty_image_values";
import { selectedOtherDevice, supportsFileReview } from "./attachment_access";
import { useChannelDevicesStore } from "./channel_hosting";
import type { ThreadPlace } from "./thread_types";

interface WindowInfo {
  id: number;
  pid: number;
  title: string;
  appName: string;
  verifiedTarget: boolean;
  isMinimized: boolean;
}
interface Preview {
  windowId: number;
  pid: number;
  appName: string;
  title: string;
  dataUrl: string;
  extractedText: string;
  verifiedTarget: boolean;
  width: number;
  height: number;
}

const unavailable =
  "The private chat or device changed. Close this picker and return to the original chat.";
const refresh = "This window is no longer available. Refresh the list and choose it again.";

function pictureOf(snapshot: Preview, window: WindowInfo) {
  if (
    !snapshot ||
    snapshot.verifiedTarget !== true ||
    snapshot.windowId !== window.id ||
    snapshot.pid !== window.pid ||
    snapshot.appName !== window.appName ||
    snapshot.title !== window.title ||
    snapshot.extractedText !== "" ||
    typeof snapshot.dataUrl !== "string" ||
    !snapshot.dataUrl.startsWith("data:image/png;base64,iVBORw0KGgo") ||
    snapshot.dataUrl.length > Math.ceil(maxMistyImageBytes / 3) * 4 + 22
  )
    throw Error(refresh);
  let data: string;
  try {
    data = atob(snapshot.dataUrl.slice(22));
  } catch {
    throw Error(refresh);
  }
  if (data.length < 24 || data.length > maxMistyImageBytes) throw Error(refresh);
  const bytes = Uint8Array.from(data, (character) => character.charCodeAt(0));
  const header = new DataView(bytes.buffer);
  if (
    header.getUint32(16) !== snapshot.width ||
    header.getUint32(20) !== snapshot.height ||
    snapshot.width < 1 ||
    snapshot.height < 1 ||
    snapshot.width > 1600 ||
    snapshot.height > 1600
  )
    throw Error(refresh);
  // Keep window metadata out of the filename and the persisted attachment.
  return new File([bytes], "Window snapshot.png", { type: "image/png" });
}

export function createSnapShotSession(
  accountId: string,
  place: ThreadPlace,
  engine: string,
  active: () => boolean,
) {
  const owner = currentDraftOwner();
  const windowKey = currentWindowId();
  const generation = useMistyDraftAttachments.getState().generation;
  const identity = { account: owner.account, profile: owner.profile, spaceId: owner.spaceId };
  let windows: WindowInfo[] = [];
  let preview: { id: string; file: File } | undefined;
  function sameOwner() {
    try {
      assertDraftOwner(owner);
    } catch {
      return false;
    }
    const drafts = useMistyDraftAttachments.getState();
    return (
      !!windowKey &&
      currentWindowId() === windowKey &&
      drafts.generation === generation &&
      owner.account === accountId &&
      drafts.accountId === accountId &&
      owner.spaceId === place.spaceId
    );
  }
  const valid = () =>
    sameOwner() &&
    active() &&
    snapShotsEnabled() &&
    supportsFileReview(engine) &&
    !selectedOtherDevice(useChannelDevicesStore.getState(), place.channelId);
  const check = () => {
    if (!valid()) throw Error(unavailable);
    if (
      (useMistyDraftAttachments.getState().drafts[place.threadId]?.length ?? 0) >=
      maxMistyDraftAttachments
    )
      throw Error("Remove an attachment in the draft first.");
  };
  async function verify() {
    check();
    const result = await verifyLocalAgentTarget(place).catch(() => {
      throw Error(unavailable);
    });
    check();
    if (
      result.ctx.account !== accountId ||
      result.agent.engine !== engine ||
      (result.channel.project_id ?? "") !== place.projectId
    )
      throw Error(unavailable);
  }

  async function list() {
    preview = undefined;
    windows = [];
    await verify();
    const rows = await invoke<WindowInfo[]>("misty_list_os_windows", { owner: identity }).catch(
      () => {
        throw Error(
          "Couldn’t list windows on this Mac. Check Screen Recording access and refresh.",
        );
      },
    );
    await verify();
    if (!Array.isArray(rows) || rows.some((row) => row?.verifiedTarget !== true))
      throw Error("Update Misty to use the private window picker.");
    const ids = new Set<number>();
    const verified: WindowInfo[] = [];
    for (const row of rows) {
      if (
        !Number.isInteger(row.id) ||
        row.id <= 0 ||
        !Number.isInteger(row.pid) ||
        row.pid <= 0 ||
        row.isMinimized !== false ||
        !row.title?.trim() ||
        !row.appName?.trim()
      )
        continue;
      if (ids.has(row.id)) throw Error(refresh);
      ids.add(row.id);
      verified.push(row);
    }
    windows = verified;
    return windows.map((row) => ({
      value: String(row.id),
      label: row.appName + " — " + row.title + " (#" + row.id + ")",
    }));
  }

  async function capture(id: string) {
    preview = undefined;
    const window = windows.find((row) => String(row.id) === id);
    if (!window) throw Error(refresh);
    await verify();
    playCaptureCue();
    const snapshot = await invoke<Preview>("misty_capture_window_snapshot", {
      owner: identity,
      request: {
        windowId: window.id,
        pid: window.pid,
        includeText: false,
        expected: { appName: window.appName, title: window.title },
      },
    }).catch(() => {
      throw Error(
        "Couldn’t capture that window. Refresh the list or check Screen Recording access for Misty.",
      );
    });
    await verify();
    preview = { id, file: pictureOf(snapshot, window) };
    return snapshot.dataUrl;
  }

  async function attach(id: string) {
    const selected = preview;
    if (!selected || selected.id !== id) throw Error("Capture a new preview before attaching it.");
    preview = undefined;
    await verify();
    const prepared = await uploadMistyImage(selected.file, {
      conversationId: place.threadId,
      canSave: valid,
    }).catch(() => {
      throw Error("Couldn’t prepare this image. Your draft is unchanged.");
    });
    try {
      await verify();
      updateMistyDraftAttachments(
        accountId,
        place.threadId,
        (items) => [...items, prepared],
        generation,
      );
    } catch (error) {
      if (sameOwner()) await deleteMistyImage(prepared).catch(() => undefined);
      else URL.revokeObjectURL(prepared.previewUrl);
      throw error;
    }
  }
  return {
    list,
    capture,
    attach,
    discard: () => {
      preview = undefined;
    },
  };
}
