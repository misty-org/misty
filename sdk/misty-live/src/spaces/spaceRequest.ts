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
