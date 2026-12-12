import { useEffect, useRef } from "react";
import { notify } from "@misty/ui";
import { subscribeAccountEvents } from "@/api/account_events";
import type { AccountEvent } from "@/api/account_event_model";
import { isLinkTargetWindow } from "@/features/app-windows";
import { openSettings } from "@/features/settings";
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

export function SecurityNotices() {
  const { user, refreshUser } = useAuth();
  const userId = user?.id ?? "";
  const refresh = useRef(refreshUser);
  useEffect(() => {
    refresh.current = refreshUser;
  }, [refreshUser]);
  useEffect(() => {
    if (!userId) return;
    return subscribeAccountEvents(userId, (event) => {
      if (event.topic === "security.new_sign_in") void newSignIn(event);
      else if (event.topic === "security.session_revoked") void sessionRevoked(event);
      else if (event.topic === "security.second_factor_changed") {
        void refresh.current();
        void useSessionsStore.getState().load();
      }
    });
  }, [userId]);
  return null;
}
