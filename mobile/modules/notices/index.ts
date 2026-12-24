import { PermissionsAndroid, Platform } from "react-native";
import { nativeModule } from "../native";

type Native = {
  addListener(event: "open", heard: (notice: unknown) => void): { remove(): void };
  takeOpened(): unknown;
  clear(code: string, space: string | null, channel: string | null): Promise<void>;
  clearAll(): void;
  allowed(): Promise<NoticeAllowances>;
  openSettings(): Promise<void>;
  /** The rest is Android's. On an iPhone the sign-in module has it. */
  mayNotify(answered: boolean): Promise<MayNotify>;
  pushAddress(serverKey: string): Promise<{ endpoint: string; p256dh: string; auth: string } | null>;
  stopNotifying(): void;
};

/** What the phone lets Misty's notifications do. It is changed in the phone's own settings. */
export type NoticeAllowances = { count: boolean; sound: boolean };
export type MayNotify = "unasked" | "granted" | "denied";

/** Missing in an app that was built before notifications were added to it. */
const native = nativeModule<Native>("MistyNotices");

/** Hears of each notification that is tapped, the one Misty was opened with first. */
export function onNoticeOpened(open: (notice: unknown) => void) {
  const heard = native?.addListener("open", open);
  const first = native?.takeOpened();
  if (first) open(first);
  return () => heard?.remove();
}

/** Takes a chat's notification off the lock screen. */
export const clearChatNotice = (spaceId: string, channel: string) => void native?.clear("chat", spaceId, channel);
/** Takes the one about agents off the lock screen. */
export const clearAgentNotice = () => void native?.clear("agents", null, null);
/** Takes the one about tasks off the lock screen. */
export const clearTaskNotice = () => void native?.clear("tasks", null, null);

/** Takes everything off the lock screen and the icon, as when another account opens. */
export const clearAllNotices = () => void native?.clearAll();
/** Nothing in an app that was built before it could tell. */
export const noticeAllowances = async () => (await native?.allowed()) ?? undefined;
export const openNoticeSettings = async () => void (await native?.openSettings());

const androidOnly = () => {
  if (!native) throw new Error("This build of Misty can't show notifications.");
  return native;
};

/** What an iPhone answers itself. `address` needs the server's own key, so only that server can send here. */
export const androidNotices = {
  mayNotify: () => androidOnly().mayNotify(false),
  askToNotify: async () => {
    // Before Android 13 an app may notify until someone turns it off.
    if (Number(Platform.Version) >= 33) await PermissionsAndroid.request(PermissionsAndroid.PERMISSIONS.POST_NOTIFICATIONS!);
    return androidOnly().mayNotify(true);
  },
  address: (serverKey: string) => androidOnly().pushAddress(serverKey),
  stopNotifying: () => native?.stopNotifying(),
};
