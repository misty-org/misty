import { setCachedResource } from "@api/cache/cachedResource";
import { channelsAPI } from "./api";
import { notifyCliConfigChanged } from "./providers";

export const CHANNELS_KEY = "engine-config/channels";

/** Changes the agent programs' channels, and shows it wherever they are listed. */
export async function changeChannels<T>(change: () => Promise<T>): Promise<T> {
  const result = await change();
  notifyCliConfigChanged();
  setCachedResource(CHANNELS_KEY, await channelsAPI.list());
  return result;
}
