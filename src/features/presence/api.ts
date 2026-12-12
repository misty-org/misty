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

const json = (body: unknown) => ({ body: JSON.stringify(body) });

export const presenceAPI = {
  myStatus: () => spaceRequest<ChosenStatus>("/me/status"),
  setMyStatus: (status: ChosenStatus, fields: readonly string[] = []) =>
    spaceRequest<ChosenStatus>(
      fields.length ? `/me/status?fields=${encodeURIComponent(fields.join(","))}` : "/me/status",
      { method: "PUT", ...json(status) },
    ),
  statuses: () =>
    spaceRequest<{ statuses: AccountStatus[] }>("/statuses").then((result) => result.statuses),
};
