import type { SpaceRequest } from "../spaces/spaceRequest";
import { callHome } from "./callHome";

export interface CallConfig {
  enabled: boolean;
  url?: string;
  max_people: number;
}

const request: SpaceRequest = (path, init) => callHome().request(path, init);
const id = (value: string) => encodeURIComponent(value);

export const callAPI = {
  callConfig: () => request<CallConfig>("/calls/config"),
  callToken: (room: string) =>
    request<{
      token: string;
      url: string;
      room: string;
      max_video_height?: number;
    }>(`/calls/${id(room)}/token`, {
      method: "POST",
    }),
  moderateCall: (
    room: string,
    action: "mute" | "remove" | "deafen" | "move",
    person: string,
    targetChannelId?: string,
  ) =>
    request<void>(`/calls/${id(room)}/moderate`, {
      method: "POST",
      body: JSON.stringify({
        action,
        person,
        ...(targetChannelId ? { target_channel_id: targetChannelId } : {}),
      }),
    }),
};
