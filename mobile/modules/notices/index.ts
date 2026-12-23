import { requireOptionalNativeModule } from "expo";

type Native = {
  addListener(event: "open", heard: (notice: unknown) => void): { remove(): void };
  takeOpened(): unknown;
  clear(space: string | null, channel: string | null): Promise<void>;
};

/** Missing in an app that was built before notifications were added to it. */
const native = requireOptionalNativeModule<Native>("MistyNotices");

/** Hears of each notification that is tapped, the one Misty was opened with first. */
export function onNoticeOpened(open: (notice: unknown) => void) {
  const heard = native?.addListener("open", open);
  const first = native?.takeOpened();
  if (first) open(first);
  return () => heard?.remove();
}

/** Takes a chat's notification off the lock screen. */
export const clearChatNotice = (spaceId: string, channel: string) => void native?.clear(spaceId, channel);
/** Takes the one about agents off the lock screen. */
export const clearAgentNotice = () => void native?.clear(null, null);
