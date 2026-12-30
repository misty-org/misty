import { useEffect, useRef } from "react";
import { notify } from "@misty/ui";
import { subscribeAccountEvents } from "@/api/account_events";
import type { AccountEvent } from "@/api/account_event_model";
import { isLinkTargetWindow } from "@/features/app-windows";
import { openSettings } from "@/features/settings";
import { openDevicesDialog } from "@/shared/lib/devices_dialog";
import { deviceTrustAPI } from "./api/device_trust";
import { DeviceNotConfirmedError, registerThisDevice } from "./devices/confirm_this_device";
import { useAuth } from "./sessions/auth_state";
import { sessionName } from "./settings/session_names";
import { useSessionsStore } from "./settings/sessions_store";

const review = { label: "Review", onSelect: () => openSettings("sessions") };

async function newSignIn(event: AccountEvent) {
  const sessions = await useSessionsStore.getState().load();
  const session = sessions?.find((item) => item.id === event.session_id);
  if (session?.current || !(await isLinkTargetWindow())) return;
  const name = session
    ? sessionName(session)
    : sessionName({ name: event.name ?? "", platform: event.platform ?? "" });
  notify({
    id: `sign-in:${event.session_id ?? name}`,
    message: `Signed in on ${name}`,
    action: review,
  });
}

async function sessionRevoked(event: AccountEvent) {
  await useSessionsStore.getState().load();
  if (!(await isLinkTargetWindow())) return;
  notify({
    id: `revoked:${event.session_id ?? ""}`,
    message: "A session was signed out because its sign-in was used twice",
    tone: "error",
    action: review,
  });
}

const confirmNotice = (id: string) => `confirm-device:${id}`;

/** A device that signed in can read nothing until it is confirmed, so this says where. */
async function confirmationRequested(event: AccountEvent) {
  if (!event.id || !(await isLinkTargetWindow())) return;
  const pending = await deviceTrustAPI.listConfirmations().catch(() => []);
  if (!pending.some((item) => item.id === event.id && item.state === "pending")) return;
  notify({
    id: confirmNotice(event.id),
    message: `${event.name || "A new device"} signed in and waits to be confirmed`,
    action: { label: "Confirm", onSelect: () => openDevicesDialog("connections") },
  });
}

export function SecurityNotices() {
  const { user, refreshUser, logout } = useAuth();
  const userId = user?.id ?? "";
  const refresh = useRef(refreshUser);
  const signOut = useRef(logout);
  useEffect(() => {
    refresh.current = refreshUser;
    signOut.current = logout;
  }, [refreshUser, logout]);
  useEffect(() => {
    if (!userId) return;
    void (async () => {
      if (!(await isLinkTargetWindow())) return;
      // Nothing could be read before it was confirmed, so everything is read again.
      if (await registerThisDevice(userId)) window.location.reload();
    })().catch((reason: unknown) => {
      // Anything else is tried again on the next start.
      if (!(reason instanceof DeviceNotConfirmedError)) return;
      notify({ message: reason.message, tone: "error" });
      void signOut.current();
    });
  }, [userId]);
  useEffect(() => {
    if (!userId) return;
    return subscribeAccountEvents(userId, (event) => {
      if (event.topic === "security.new_sign_in") void newSignIn(event);
      else if (event.topic === "security.device_confirmation_requested")
        void confirmationRequested(event);
      else if (event.topic === "security.session_revoked") void sessionRevoked(event);
      else if (event.topic === "security.second_factor_changed") {
        void refresh.current();
        void useSessionsStore.getState().load();
      }
    });
  }, [userId]);
  return null;
}
