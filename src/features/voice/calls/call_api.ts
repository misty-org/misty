import { spaceRequest } from "@/features/spaces";

export interface CallConfig {
  enabled: boolean;
  url?: string;
  max_people: number;
}

const id = (value: string) => encodeURIComponent(value);

export const callAPI = {
  callConfig: () => spaceRequest<CallConfig>("/calls/config"),
  callToken: (room: string) =>
    spaceRequest<{
      token: string;
      url: string;
      room: string;
      people?: string[];
      max_video_height?: number;
    }>(`/calls/${id(room)}/token`, {
      method: "POST",
    }),
  moderateCall: (room: string, action: "mute" | "remove", person: string) =>
    spaceRequest<void>(`/calls/${id(room)}/moderate`, {
      method: "POST",
      body: JSON.stringify({ action, person }),
    }),
};
