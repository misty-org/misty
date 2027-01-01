/** Sends one request to the owner's Misty server. It throws an error with a `status` when the server refuses. */
export type ServerRequest = <T>(
  path: string,
  init?: {
    method?: string;
    headers?: Record<string, string>;
    body?: string | Uint8Array<ArrayBuffer>;
  },
) => Promise<T>;

/** Asks the server about a Space. Each client brings its own, with its sign-in and its errors. Only some can send files. */
export type SpaceRequest<Body = string> = <T = void>(
  path: string,
  init?: {
    method?: string;
    headers?: Record<string, string>;
    body?: Body;
    signal?: AbortSignal;
    /** Is given what the client already had while the server answers, where the client keeps it. */
    onCached?: (value: never) => void;
  },
) => Promise<T>;

export const spacePath = (spaceId: string) => `/spaces/${encodeURIComponent(spaceId)}`;

/** The status an error of a request carries, when the server refused it. */
export const errorStatus = (error: unknown): number | undefined => {
  const status = (error as { status?: unknown } | null)?.status;
  return typeof status === "number" ? status : undefined;
};

/** The agent that asks for something, or is in a room, on its person's behalf. */
export interface AgentCaller {
  id: string;
  name: string;
}
