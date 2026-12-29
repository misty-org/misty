import { Platform } from "react-native";
import { androidNotices } from "../notices";
import { nativeModule } from "../native";

export const DOMAIN_DEVICE_CONFIRM = "misty.device.confirm.v1";
export const DOMAIN_DEVICE_REVOKE = "misty.device.revoke.v1";
export const DOMAIN_BOT_CARD = "misty.bot.card.v1";
export const DOMAIN_AUTOMATION_SCRIPT = "misty.bot.automation.script.v1";
export const DOMAIN_APPROVAL_ANSWER = "misty.bot.approval.v1";

export type SignedRecordResult = {
  signature: string;
  signerDeviceId: string;
  signerJkt: string;
  issuedAt: number;
};

export type DeviceIdentityResult = {
  deviceId: string;
  jkt: string;
  jwk: Record<string, unknown>;
};

export type DeviceKeysResult = {
  deviceId: string;
  userPresentJkt: string;
  userPresentJwk: Record<string, unknown>;
  backgroundJkt: string;
  backgroundJwk: Record<string, unknown>;
};

export type AccountStreamEvent = {
  topic: string;
  id?: string;
  [key: string]: unknown;
};

type Native = {
  start(ask: string): Promise<string>;
  stop(id: string): void;
  authenticateUserPresence(reason: string): Promise<boolean>;
  devicePresenceKey(origin: string): Promise<DeviceIdentityResult>;
  signRecordWithPresence(
    origin: string,
    domain: string,
    payloadJson: string,
    version: number,
    reason: string,
  ): Promise<SignedRecordResult>;
  mayNotify(): Promise<"unasked" | "granted" | "denied">;
  askToNotify(): Promise<"unasked" | "granted" | "denied">;
  pushAddress(): Promise<{ token: string; environment: "sandbox" | "production" } | null>;
  stopNotifying(): void;
  cropPicture(from: string, to: string, width: number, height: number): Promise<void>;
  openPage(url: string): Promise<void>;
  closePage(): void;
};

const native = nativeModule<Native>("MistySession");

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
  /** That account isn't signed in here any more. */
  ended: boolean;
  /** Who was let in, when the answer signed someone in. */
  account: string | null;
};

export type Ask = {
  method?: "GET" | "POST" | "PUT" | "PATCH" | "DELETE";
  /** Whose session goes with it, when it isn't the account that is open. Empty for nobody's. */
  account?: string;
  body?: unknown;
  /** Base64-encoded raw bytes (e.g. application/octet-stream attachment upload). */
  bytesBase64?: string;
  /** Safe extra request headers such as Idempotency-Key or Content-Type. */
  headers?: Record<string, string>;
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

/** The account whose session goes with what is asked from now on. The engine holds one for each account on this phone. */
let acting = "";
export const actAs = (account?: string) => void (acting = account ?? "");
/** Whoever was just let in is the one who asks from here on. */
function letIn<Told extends { account: string | null }>(told: Told) {
  if (told.account) acting = told.account;
  return told;
}

/** The engine outlives a reload of the app's JavaScript, so names from before must not come again. */
const sitting = Date.now().toString(36);
let started = 0;
export async function start<Value>(ask: Record<string, unknown>, signal?: AbortSignal): Promise<Value> {
  if (signal?.aborted) throw new NoAnswer("aborted");
  const id = `${sitting}-${++started}`;
  const stop = () => engine().stop(id);
  signal?.addEventListener("abort", stop);
  try {
    const told = JSON.parse(await engine().start(JSON.stringify({ account: acting, ...ask, request: id }))) as Value | { error: NoAnswer["why"]; detail: string };
    if (told && typeof told === "object" && "error" in told) throw new NoAnswer(told.error, told.detail);
    return told as Value;
  } finally {
    signal?.removeEventListener("abort", stop);
  }
}

/** Asks a server for something. `base` is its API's address, and `path` starts with a slash. Tokens never come back. */
export const request = async (base: string, path: string, { method = "GET", signal, picture, saveTo, ...ask }: Ask = {}) =>
  letIn(await start<Answer>({ ...ask, do: "request", base, path, method, picture: pathOf(picture), saveTo: pathOf(saveTo) }, signal));

/** Waits up to `seconds` for a computer to let this phone in. */
export const approval = async (base: string, device: string, seconds: number, signal: AbortSignal) =>
  letIn(await start<{ result: "approved" | "refused" | "expired"; account: string | null }>({ do: "approval", base, device, seconds }, signal)).result;

/** Whether this phone holds a session of the open account with a server. It doesn't ask the server. */
export const isSignedIn = async (base: string) => (await start<{ result: boolean }>({ do: "signedIn", base })).result;

/** Ends an account's session, the open one's unless it says otherwise, and forgets it here even if the server can't be told. */
export const signOut = (base: string, account = acting) => start<unknown>({ do: "signOut", base, account });

/** Returns this device's ID and background DPoP public key for `base`. */
export const deviceIdentity = (base: string) => start<DeviceIdentityResult>({ do: "deviceIdentity", base });

/** Says no before a sign-in starts on a phone that can't make the key for its owner, such as one without a screen lock. */
export const readyToSignIn = async (base: string) => void (await engine().devicePresenceKey(base));

/** The keys that say which phone this is: one that needs the person's face, finger or code, and one that works on its own. */
export async function deviceKeys(base: string): Promise<DeviceKeysResult> {
  const background = await deviceIdentity(base);
  const presence = await engine().devicePresenceKey(base);
  return {
    // Android's half doesn't know the phone's ID, which the engine keeps.
    deviceId: presence.deviceId || background.deviceId,
    userPresentJkt: presence.jkt,
    userPresentJwk: presence.jwk,
    backgroundJkt: background.jkt,
    backgroundJwk: background.jwk,
  };
}

/** Signs a `misty-host+jwt` proof for calling a remote computer on the owner's account. */
export async function hostProof(
  base: string,
  input: { requestId: string; targetDeviceId: string; op: string; args: string },
): Promise<string> {
  const res = await start<{ proof: string }>({ do: "hostProof", base, ...input });
  return res.proof;
}

/** Reads the next batch of live SSE events from `/me/events`. */
export const pollEvents = (base: string, seconds = 25, signal?: AbortSignal) =>
  start<{ events: AccountStreamEvent[]; ended: boolean }>({ do: "pollEvents", base, seconds }, signal);

/** Asks for the person's face or finger, or their phone's code. */
export const authenticateUserPresence = (reason: string) => engine().authenticateUserPresence(reason);

/** Signs a record with the key that only works while its owner confirms it. */
export async function signRecordWithPresence(
  base: string,
  domain: string,
  payloadJson: string,
  version: number,
  reason: string,
): Promise<SignedRecordResult> {
  const signed = await engine().signRecordWithPresence(base, domain, payloadJson, version, reason);
  return signed.signerDeviceId ? signed : { ...signed, signerDeviceId: (await deviceIdentity(base)).deviceId };
}

/** Signs a record with the key that works on its own, for what gives nobody more than they had. */
export const signRecord = (base: string, domain: string, payloadJson: string, version: number) =>
  start<SignedRecordResult>({ do: "signRecord", base, domain, payload: payloadJson, version });

const onAndroid = Platform.OS === "android";
export const mayNotify = () => (onAndroid ? androidNotices.mayNotify() : engine().mayNotify());
export const askToNotify = () => (onAndroid ? androidNotices.askToNotify() : engine().askToNotify());

/** Where a server sends this phone's notifications, as it wants to be told. Android needs the server's own key for that. */
export async function pushAddress(serverKey: () => Promise<string | undefined>) {
  if (!onAndroid) {
    const address = await engine().pushAddress();
    return address && { kind: "apns" as const, ...address };
  }
  const key = await serverKey();
  const address = key ? await androidNotices.address(key) : null;
  return address && { kind: "webpush" as const, ...address };
}

/** Nothing is delivered here any more until the next `pushAddress`. */
export const stopNotifying = () => (onAndroid ? androidNotices.stopNotifying() : engine().stopNotifying());
/** Writes the middle of a picture as a PNG of this size. */
export const cropPicture = (from: string, to: string, width: number, height: number) => engine().cropPicture(pathOf(from)!, pathOf(to)!, width, height);
/** Shows another service's own page over the app, in the system's browser. Ends when it is closed. Misty can't read what is typed there. */
export const openPage = (url: string) => engine().openPage(url);
export const closePage = () => engine().closePage();
