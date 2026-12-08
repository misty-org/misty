import { spaceRequest } from "@/features/spaces";

export type PresenceStatus = "online" | "idle" | "dnd" | "offline";

export interface AccountStatus {
  user_id: string;
  status: PresenceStatus;
  custom_text?: string;
  custom_emoji?: string;
  custom_expires_at?: string | null;
}

export interface ChosenStatus {
  chosen: "online" | "dnd" | "invisible";
  custom_text?: string;
  custom_emoji?: string;
  custom_expires_at?: string | null;
}

export interface CallConfig {
  enabled: boolean;
  url?: string;
  max_people: number;
}

const json = (body: unknown) => ({ body: JSON.stringify(body) });
const id = (value: string) => encodeURIComponent(value);

export const directAPI = {
  myStatus: () => spaceRequest<ChosenStatus>("/me/status"),
  setMyStatus: (status: ChosenStatus, fields: readonly string[] = []) =>
    spaceRequest<ChosenStatus>(
      fields.length ? `/me/status?fields=${encodeURIComponent(fields.join(","))}` : "/me/status",
      { method: "PUT", ...json(status) },
    ),
  statuses: () =>
    spaceRequest<{ statuses: AccountStatus[] }>("/statuses").then((result) => result.statuses),

  callConfig: () => spaceRequest<CallConfig>("/calls/config"),
  callToken: (room: string) =>
    spaceRequest<{ token: string; url: string; room: string; people?: string[] }>(
      `/calls/${id(room)}/token`,
      {
        method: "POST",
      },
    ),
  moderateCall: (room: string, action: "mute" | "remove", person: string) =>
    spaceRequest<void>(`/calls/${id(room)}/moderate`, {
      method: "POST",
      ...json({ action, person }),
    }),
};
