import { callAPI } from "./call_api";

const ROOM_CHECK_MS = 5_000;

export interface CallRoomCheck {
  people?: string[];
  full: boolean;
  token?: string;
  url?: string;
  max_video_height?: number;
  limited?: boolean;
}

export const callLimitReached = (error: unknown) =>
  Boolean(
    error &&
    typeof error === "object" &&
    (error as { code?: unknown }).code === "call_limit_reached",
  );

const isFull = (error: unknown) =>
  Boolean(error && typeof error === "object" && (error as { code?: unknown }).code === "room_full");

export function checkCallRoom(room: string): Promise<CallRoomCheck> {
  return new Promise((resolve) => {
    const timer = setTimeout(() => resolve({ full: false }), ROOM_CHECK_MS);
    callAPI
      .callToken(room)
      .then(
        ({ people, token, url, max_video_height }) => ({
          full: false,
          ...(typeof token === "string" && token ? { token } : {}),
          ...(typeof url === "string" && url ? { url } : {}),
          ...(typeof max_video_height === "number" && max_video_height > 0
            ? { max_video_height }
            : {}),
          ...(Array.isArray(people)
            ? { people: people.filter((id): id is string => typeof id === "string") }
            : {}),
        }),
        (error: unknown) => ({
          full: isFull(error),
          ...(callLimitReached(error) ? { limited: true } : {}),
        }),
      )
      .then((check) => {
        clearTimeout(timer);
        resolve(check);
      });
  });
}
