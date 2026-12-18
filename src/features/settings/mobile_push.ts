import { invoke } from "@tauri-apps/api/core";
import { apiRequest } from "@/api/client/request";
import { useMessageNotices, type MessageNoticePrefs } from "@/shared/lib/message_notices";
import { isMobileApp } from "@/shared/platform/mobile";
import { hasTauriInternals } from "@/shared/platform/tauri";

export type PushCapability = "not-asked" | "ready" | "needs-distributor" | "denied";

export type PushTarget =
  | { kind: "apns"; environment: "sandbox" | "production"; token: string }
  | { kind: "apns_start"; environment: "sandbox" | "production"; token: string }
  | { kind: "apns_activity"; environment: "sandbox" | "production"; thread: string; token: string }
  | { kind: "webpush"; endpoint: string; p256dh: string; auth: string };

function canInvokeMobilePush(): boolean {
  return isMobileApp() && hasTauriInternals();
}

export async function getPushCapability(): Promise<PushCapability> {
  if (!canInvokeMobilePush()) return "denied";
  return invoke<PushCapability>("push_capability");
}

export async function requestPushPermission(): Promise<PushCapability> {
  if (!canInvokeMobilePush()) return "denied";
  const cap = await invoke<PushCapability>("push_request");
  if (cap === "ready") {
    void syncMobilePushTargets().catch(() => undefined);
  }
  return cap;
}

export async function setMobileBadge(count: number): Promise<void> {
  if (!canInvokeMobilePush()) return;
  await invoke("push_set_badge", { count: Math.max(0, Math.floor(count)) }).catch(() => undefined);
}

export async function removeDeliveredNotifications(thread: string): Promise<void> {
  if (!canInvokeMobilePush()) return;
  await invoke("push_remove_delivered", { thread }).catch(() => undefined);
}

export async function syncMobilePushTargets(): Promise<void> {
  if (!canInvokeMobilePush()) return;
  const targets = await invoke<PushTarget[]>("push_targets");
  for (const target of targets) {
    if (target.kind === "apns_activity") {
      await apiRequest(
        `/v1/me/sessions/current/push/activities/${encodeURIComponent(target.thread)}`,
        {
          method: "PUT",
          body: JSON.stringify({ environment: target.environment, token: target.token }),
        },
      );
    } else {
      await apiRequest("/v1/me/sessions/current/push", {
        method: "PUT",
        body: JSON.stringify(target),
      });
    }
  }
}

export async function syncMobilePushFilter(prefs: MessageNoticePrefs): Promise<void> {
  if (!isMobileApp()) return;
  await apiRequest("/v1/me/sessions/current/push/filter", {
    method: "PUT",
    body: JSON.stringify({ spaces: prefs.spaces, muted: prefs.muted }),
  });
}

export function installMobilePushSync(): () => void {
  if (!isMobileApp()) return () => undefined;
  let lastKey = "";
  const pushNow = (prefs: MessageNoticePrefs) => {
    const nextKey = `${prefs.spaces}:${prefs.muted.join(",")}`;
    if (nextKey === lastKey) return;
    lastKey = nextKey;
    void syncMobilePushFilter(prefs).catch(() => undefined);
  };
  pushNow(useMessageNotices.getState().value);
  void syncMobilePushTargets().catch(() => undefined);
  return useMessageNotices.subscribe((state) => pushNow(state.value));
}
