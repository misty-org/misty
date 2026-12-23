import { requireOptionalNativeModule } from "expo";

type Native = {
  start(ask: string): Promise<string>;
  stop(id: string): void;
  mayNotify(): Promise<"unasked" | "granted" | "denied">;
  askToNotify(): Promise<"unasked" | "granted" | "denied">;
  pushAddress(): Promise<{ token: string; environment: "sandbox" | "production" } | null>;
  stopNotifying(): void;
  squarePicture(from: string, to: string, side: number): Promise<void>;
};

const native = requireOptionalNativeModule<Native>("MistySession");

/** False in an app that was built before the sign-in engine was added to it. */
export const hasEngine = Boolean(native);

/** The server gave no answer: it couldn't be reached, the request was given up, or it couldn't be made. */
export class NoAnswer extends Error {
  constructor(
    readonly why: "unreachable" | "aborted" | "locked" | "invalid",
    detail?: string,
  ) {
    super(detail || why);
  }
}

export type Answer = {
  status: number;
  /** What came as JSON, or as text. */
  body: unknown;
  /** Seconds to wait before asking again. */
  retryAfter: number | null;
  /** Nobody is signed in here any more. */
  ended: boolean;
};

export type Ask = {
  method?: "GET" | "POST" | "PUT" | "DELETE";
  body?: unknown;
  /** A PNG to send as the body. */
  picture?: string;
  /** Where to write the answer, instead of giving it back. */
  saveTo?: string;
  /** Names something to make only once, however many times it is asked for. */
  once?: string;
  /** How long to wait. 30 unless it says otherwise. */
  seconds?: number;
  signal?: AbortSignal;
};

/** The engine takes a path, not an address. */
const pathOf = (uri?: string) => uri && decodeURIComponent(uri.replace(/^file:\/\//, ""));
const engine = () => {
  if (!native) throw new Error("This build of Misty has no sign-in engine.");
  return native;
};

let started = 0;
async function start<Value>(ask: Record<string, unknown>, signal?: AbortSignal): Promise<Value> {
  if (signal?.aborted) throw new NoAnswer("aborted");
  const id = `${++started}`;
  const stop = () => engine().stop(id);
  signal?.addEventListener("abort", stop);
  try {
    const told = JSON.parse(await engine().start(JSON.stringify({ ...ask, id }))) as Value | { error: NoAnswer["why"]; detail: string };
    if (told && typeof told === "object" && "error" in told) throw new NoAnswer(told.error, told.detail);
    return told as Value;
  } finally {
    signal?.removeEventListener("abort", stop);
  }
}

/** Asks a server for something. `base` is its API's address, and `path` starts with a slash. Tokens never come back. */
export const request = (base: string, path: string, { method = "GET", signal, picture, saveTo, ...ask }: Ask = {}) =>
  start<Answer>({ ...ask, do: "request", base, path, method, picture: pathOf(picture), saveTo: pathOf(saveTo) }, signal);

/** Waits up to `seconds` for a computer to let this phone in. */
export const approval = async (base: string, device: string, seconds: number, signal: AbortSignal) =>
  (await start<{ result: "approved" | "refused" | "expired" }>({ do: "approval", base, device, seconds }, signal)).result;

/** Whether this phone holds a session with a server. It doesn't ask the server. */
export const isSignedIn = async (base: string) => (await start<{ result: boolean }>({ do: "signedIn", base })).result;

/** Ends the session, and forgets it here even if the server can't be told. */
export const signOut = (base: string) => start<unknown>({ do: "signOut", base });

export const mayNotify = () => engine().mayNotify();
export const askToNotify = () => engine().askToNotify();
export const pushAddress = () => engine().pushAddress();
/** Apple stops delivering here until the next `pushAddress`. */
export const stopNotifying = () => engine().stopNotifying();
export const squarePicture = (from: string, to: string, side: number) => engine().squarePicture(pathOf(from)!, pathOf(to)!, side);
