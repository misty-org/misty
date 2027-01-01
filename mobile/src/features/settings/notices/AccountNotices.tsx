import { accountClosingMessage } from "@misty/core/account/accountLimitMessages";
import { PassingNotice } from "@misty-ui/mobile";
import { useNavigation } from "@react-navigation/native";
import { useEffect } from "react";
import { sessionName } from "@/features/account/words";
import { onAccountEvent, type AccountEvent } from "@/state/accountEvents";
import { useAccount } from "@/state/accountStore";
import { useDeviceTrust } from "@/state/deviceTrustStore";
import { pendingDevices } from "@/state/pendingDevices";
import { alertsKey, alertsMessage, useServerAlerts, watchServer } from "@/state/serverAlerts";
import { tellWhatsNew } from "@/state/whatsNew";
import type { PagesNavigation } from "@/app/shell/pages";
import { say, unsay, usePassing } from "./passing";

const text = (value: unknown) => (typeof value === "string" ? value : "");
/** What was closed already since Misty opened. */
const closed = new Set<string>();

/** On these pages the person is dealing with the new device already, and a notice would only cover it. */
const letsDevicesIn = (navigation: PagesNavigation) =>
  ["ApproveSignIn", "ConfirmDevice"].includes(navigation.getState()?.routes.at(-1)?.name ?? "");

/** Tells about the account itself wherever the person is: who signed in, that it is closing, and how the server they run is. */
export function AccountNotices() {
  const navigation = useNavigation<PagesNavigation>();
  const runsServer = useAccount((state) => state.account?.runsServer);
  const deleteAt = useAccount((state) => state.account?.deleteAt);
  const alerts = useServerAlerts((state) => state.alerts);
  const confirmations = useDeviceTrust((state) => state.confirmations);
  const [asking] = pendingDevices(confirmations);
  const news = usePassing((state) => state.waiting[0]);

  useEffect(() => {
    const review = { label: "Review", onPress: () => navigation.navigate("Sessions") };
    const signedIn = async (event: AccountEvent) => {
      await useAccount
        .getState()
        .loadSessions()
        .catch(() => undefined);
      const session = useAccount.getState().sessions?.find((item) => item.id === event.session_id);
      if (session?.current || letsDevicesIn(navigation)) return;
      const name = session
        ? sessionName(session)
        : sessionName({ name: text(event.name), platform: text(event.platform) });
      say({
        id: `sign-in:${text(event.session_id) || name}`,
        message: `Signed in on ${name}`,
        action: review,
      });
    };
    return onAccountEvent((event) => {
      if (event.topic === "security.new_sign_in") void signedIn(event);
      else if (event.topic === "security.session_revoked")
        say({
          id: `revoked:${text(event.session_id)}`,
          message: "A session was signed out because its sign-in was used twice",
          tone: "error",
          action: review,
        });
    });
  }, [navigation]);

  useEffect(() => void useDeviceTrust.getState().load(), []);
  useEffect(() => {
    if (!asking) return unsay("confirm-device");
    const key = `confirm:${asking.id}`;
    if (closed.has(key) || letsDevicesIn(navigation)) return;
    say({
      id: "confirm-device",
      message: `${asking.target_name || "A new device"} signed in and waits to be confirmed`,
      stays: true,
      action: { label: "Confirm", onPress: () => navigation.navigate("ConfirmDevice") },
      onClose: () => closed.add(key),
    });
  }, [asking, navigation]);

  useEffect(() => tellWhatsNew(() => navigation.navigate("WhatsNew")), [navigation]);
  useEffect(() => (runsServer ? watchServer() : undefined), [runsServer]);
  useEffect(() => {
    const key = alertsKey(alerts);
    if (!key) return unsay("server");
    if (!closed.has(key))
      say({
        id: "server",
        message: alertsMessage(alerts),
        stays: true,
        onClose: () => closed.add(key),
      });
  }, [alerts]);

  useEffect(() => {
    if (!deleteAt) return unsay("closing");
    const key = `closing:${deleteAt}`;
    if (closed.has(key)) return;
    const action = {
      label: "Export",
      onPress: () => navigation.navigate("Profile", { exporting: true }),
    };
    say({
      id: "closing",
      message: accountClosingMessage(new Date(deleteAt).toISOString()),
      stays: true,
      action,
      onClose: () => closed.add(key),
    });
  }, [deleteAt, navigation]);

  if (!news) return null;
  const close = () => {
    news.onClose?.();
    unsay(news.id);
  };
  const { action } = news;
  return (
    <PassingNotice
      key={news.id}
      message={news.message}
      tone={news.tone}
      action={
        action && {
          label: action.label,
          onPress: () => {
            close();
            action.onPress();
          },
        }
      }
      goesAfter={news.stays || news.tone === "error" ? undefined : 8000}
      onClose={close}
    />
  );
}
