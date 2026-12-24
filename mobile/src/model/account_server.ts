import { accountLimitMessages } from "@misty/work/account/account_limit_messages";
import { avatarOutline } from "@misty/work/spaces/avatar_decoration";
import { isJoinPending } from "@misty/work/spaces/spaces_api";
import { Directory, File, Paths } from "expo-file-system";
import { Platform } from "react-native";
import * as engine from "../../modules/session";
import { FieldProblem, type Account, type AccountClient, type AccountComputer, type Confirming, type Proof, type Session, type SetupStep, type Status, type Stop } from "./account_types";
import { exported, saved } from "./account_saved";
import { googleSignIn } from "./google_sign_in";
import { apiOf, website } from "./servers";

// The account pages' requests to a real server. The engine in `modules/session` sends them: it holds the
// key and the tokens, and this only sees what comes back.

const unreachable = "Misty can't be reached. Check your connection and try again.";
const wrongCode = "That code didn't work. Check it and try again.";
const deadInvite = "This invite no longer works. Ask for a new one.";
const google = "This account signs in with Google. Use Continue with Google instead.";

/** What a refusal is called by, a code or the server's own words, and what to say instead. */
type Says = Record<string, string | Error>;
const always: Says = {
  ...accountLimitMessages,
  content_not_allowed: "That can't be used here. Try something else.",
};

/** The server can't be reached, rather than having said no. */
export class Unreachable extends Error {
  constructor() {
    super(unreachable);
  }
}

const phoneName = () => (Platform.OS === "android" ? "Android phone" : Platform.OS === "ios" && Platform.isPad ? "iPad" : "iPhone");
const field = (body: unknown, name: string) => (body && typeof body === "object" ? (body as Record<string, unknown>)[name] : undefined);
const textOf = (value: unknown) => (typeof value === "string" ? value : "");
const time = (value: string) => new Date(value).getTime();
/** "username already taken" as a sentence. */
const sentence = (text: string) => `${text.slice(0, 1).toUpperCase()}${text.slice(1)}${/[.!?]$/.test(text) ? "" : "."}`;
const pause = (length: number, signal: AbortSignal) =>
  new Promise<void>((done) => {
    const timer = setTimeout(done, length);
    signal.addEventListener("abort", () => {
      clearTimeout(timer);
      done();
    });
  });

function tooMany(seconds: number | null) {
  const minutes = Math.ceil((seconds ?? 60) / 60);
  return minutes <= 1 ? "Too many tries. Wait a minute, then try again." : `Too many tries. Try again in ${minutes} minutes.`;
}

type Me = {
  id: string;
  username: string;
  email: string;
  provider: string;
  avatar_version: number;
  avatar_decoration?: unknown;
  banner_version?: number;
  server_owner?: boolean;
  created_at: string;
  delete_at?: string | null;
  second_factor: boolean;
};
type Device = { id: string; name: string; platform: string; main: boolean; last_seen_at: string; online: boolean };
type ServerSession = { id: string; name: string; platform: string; app_version: string; last_used_at: string; current: boolean; client?: string; device_id?: string };
type ServerSpace = { id: string; name: string; role: string; member_count: number };
type Chosen = { chosen: Status["showing"]; custom_text?: string; custom_emoji?: string; custom_expires_at?: string | null };

const pictures = new Directory(Paths.cache, "people");
const computerPlatforms = ["macos", "windows", "linux"];

type Wiring = {
  /** Where the chosen server's API is. */
  api: () => string;
  /** Nothing else can be done with this account until that changes. */
  stopped: (stop: Stop) => void;
  /** This phone waits to be confirmed on another device, or no longer does. */
  confirming: (waiting: Confirming | undefined) => void;
};

export function serverClient({ api, stopped, confirming }: Wiring): AccountClient {
  // What was typed to sign in, until the link in the email or the second code lets the person in.
  let entering: { email: string; password: string } | undefined;
  let challenge = "";
  let asking = "";

  /** Turns an answer that says no into an error whose message can be shown. */
  function refusal({ status, body, retryAfter, ended }: engine.Answer, says: Says = {}): Error {
    const code = textOf(field(body, "code")) || textOf(body);
    const said = says[code] ?? always[code];
    if (ended) {
      stopped("expired");
      return new Error("Your session ended. Sign in again.");
    }
    if (code === "account_suspended") {
      stopped("suspended");
      return new Error("This account is suspended, so nobody can sign in to it.");
    }
    if (code === "app_update_required") {
      stopped("update");
      return new Error("This version of Misty is too old. Update it, then try again.");
    }
    if (said) return typeof said === "string" ? new Error(said) : said;
    if (status === 429) return new Error(tooMany(retryAfter));
    if (status >= 500) return new Error("Misty's server has a problem. Try again in a moment.");
    const words = textOf(field(body, "message")) || textOf(field(body, "error")) || (typeof body === "string" && /^[^<{]{8,200}$/.test(body) ? body : "");
    return new Error(words ? sentence(words) : "Something went wrong. Try again.");
  }

  /** Any answer the server gives. It throws only if there was none. */
  const send = (path: string, options?: engine.Ask) =>
    engine.request(api(), path, options).catch((error: unknown) => {
      if (!(error instanceof engine.NoAnswer) || error.why === "aborted") throw error;
      if (error.why === "unreachable") throw new Unreachable();
      throw new Error(error.why === "locked" ? "Unlock your phone, then try again." : "Something went wrong. Try again.");
    });

  async function ask<Value>(path: string, { says, ...options }: engine.Ask & { says?: Says } = {}): Promise<Value> {
    const answer = await send(path, options);
    if (answer.status >= 300) throw refusal(answer, says);
    return answer.body as Value;
  }

  /** Ends the session, and takes what the account kept in files off this phone. */
  async function leave() {
    // If the server can't be told, it would go on sending this phone what the account gets.
    engine.stopNotifying();
    await engine.signOut(api()).catch(() => undefined);
    // The faces of the other accounts here are shown wherever one can be opened.
    const shown = new Set((saved.others ?? []).flatMap(({ account: other }) => [other.picture, other.banner]).map((uri) => uri?.split("/").pop()));
    if (pictures.exists) for (const item of pictures.list()) if (!shown.has(item.name)) item.delete();
    if (exported.exists) exported.delete();
  }

  /** A person's picture, kept on this phone. Without one, or if it can't be had, they get their drawn face. */
  async function picture(id: string, version: number | undefined, path: string) {
    if (!version) return undefined;
    const file = new File(pictures, `${id}-${version}.png`);
    if (file.exists) return file.uri;
    if (!pictures.exists) pictures.create({ intermediates: true });
    const answer = await send(`${path}?v=${version}`, { saveTo: file.uri }).catch(() => undefined);
    return answer?.status === 200 ? file.uri : undefined;
  }

  async function account(): Promise<Account> {
    const me = await ask<Me>("/me");
    return {
      id: me.id,
      username: me.username,
      email: me.email,
      provider: me.provider === "google" ? "google" : "misty",
      picture: await picture(me.id, me.avatar_version, "/me/avatar"),
      outline: avatarOutline(me.avatar_decoration),
      banner: await picture(`banner-${me.id}`, me.banner_version, "/me/banner"),
      createdAt: time(me.created_at),
      deleteAt: me.delete_at ? time(me.delete_at) : undefined,
      twoFactor: me.second_factor,
      runsServer: me.server_owner === true,
    };
  }

  type Trust = { confirmed: boolean; confirmation?: { state: string; expires_at: string } | null; short_code?: string };
  let waitingToConfirm: AbortController | undefined;
  /** Sends the keys this phone signs with. It is either known already, or gets a code to be confirmed with. */
  async function introduce() {
    const keys = await engine.deviceKeys(api());
    return ask<Trust>("/me/device-confirmations/current", {
      method: "POST",
      body: {
        device_id: keys.deviceId,
        name: phoneName(),
        platform: Platform.OS === "android" ? "android" : "ios",
        user_present_jkt: keys.userPresentJkt,
        user_present_jwk: keys.userPresentJwk,
        background_jkt: keys.backgroundJkt,
        background_jwk: keys.backgroundJwk,
      },
    });
  }
  /** Nothing of the account can be read until another of its devices confirms this phone. It waits for that here. */
  async function confirmed() {
    const waiting = (waitingToConfirm = new AbortController());
    const { signal } = waiting;
    try {
      let given = await introduce();
      while (!given.confirmed) {
        const { confirmation, short_code: code } = given;
        if (!confirmation || !code) throw new Error("Something went wrong. Try again.");
        const expiresAt = time(confirmation.expires_at);
        confirming({ code, expiresAt });
        let now: Trust = given;
        while (!now.confirmed && Date.now() < expiresAt) {
          await pause(3000, signal);
          if (signal.aborted) throw new Error("This phone wasn't confirmed, so it isn't signed in.");
          const answer = await send("/me/device-confirmations/current").catch(() => undefined);
          // A phone that loses its connection while it waits just asks again.
          if (!answer || answer.status === 429 || answer.status >= 500) continue;
          if (answer.ended || field(field(answer.body, "confirmation"), "state") === "refused") throw new Error("Your other device refused this phone, so it isn't signed in.");
          if (answer.status >= 300) throw refusal(answer);
          now = answer.body as Trust;
        }
        given = now.confirmed ? now : await introduce();
      }
    } catch (error) {
      confirming(undefined);
      await engine.signOut(api()).catch(() => undefined);
      throw error;
    } finally {
      if (waitingToConfirm === waiting) waitingToConfirm = undefined;
    }
  }

  async function signedIn() {
    await confirmed();
    const me = await account().catch((error: unknown) => {
      confirming(undefined);
      throw error;
    });
    entering = undefined;
    challenge = "";
    return me;
  }

  const signInWords: Says = {
    "invalid credentials": "Email or password is incorrect.",
    use_google: google,
  };
  /** Whether the server wants a code from the authenticator app first. */
  function wantsCode(answer: engine.Answer) {
    if (field(answer.body, "code") !== "second_factor_required") return false;
    challenge = textOf(field(answer.body, "challenge"));
    return true;
  }
  const signIn: AccountClient["signIn"] = async (email, password) => {
    await engine.readyToSignIn(api());
    entering = { email, password };
    const answer = await send("/login", { method: "POST", body: { email, password } });
    if (answer.status === 200) return signedIn();
    if (field(answer.body, "code") === "email_not_confirmed") return "confirm_email";
    if (!wantsCode(answer)) throw refusal(answer, signInWords);
    return "second_factor";
  };
  const proven = (proof: Proof) => ("password" in proof ? { password: proof.password } : { reauthentication_token: proof.googleToken });
  /** Writes what was picked in the shape the server takes, ready to be sent. */
  async function cut(uri: string, width: number, height: number) {
    const ready = new File(Paths.cache, "picture.png");
    await engine.cropPicture(uri, ready.uri, width, height);
    return ready.uri;
  }

  const spaces = async () => (await ask<{ spaces: ServerSpace[] }>("/spaces")).spaces;
  const computers = async (signal?: AbortSignal): Promise<AccountComputer[]> =>
    (await ask<{ devices: Device[] }>("/me/devices", { signal })).devices
      .filter((device) => computerPlatforms.includes(device.platform))
      .map(({ id, name, online, main, last_seen_at }) => ({ id, name: name || "Computer", online, main, lastSeenAt: time(last_seen_at) }))
      // The main one first, then the ones that can take work now.
      .sort((a, b) => Number(b.main) - Number(a.main) || Number(b.online) - Number(a.online) || b.lastSeenAt - a.lastSeenAt);

  /** Tells the server where to send this phone's notifications. The address can change, so it is told again as Misty opens. */
  async function takeNotifications() {
    // A server that sends no push has no key to give.
    const address = await engine.pushAddress(async () => (await ask<{ key: string }>("/me/sessions/current/push/key").catch(() => undefined))?.key);
    if (address) await ask("/me/sessions/current/push", { method: "PUT", body: address });
  }

  const code = (says: string): Says => ({ wrong_code: says, second_factor_expired: "That took too long. Sign in again.", second_factor_off: "Two-factor is already off." });
  const badProof: Says = { account_reauthentication_failed: "That password didn't work. Try again." };

  return {
    register: async ({ username, email, password }) => {
      await engine.readyToSignIn(api());
      entering = { email, password };
      const answer = await send("/register", { method: "POST", body: { username, email, password } });
      if (answer.status === 201) return signedIn();
      if (answer.status === 202) return "confirm_email";
      throw refusal(answer, {
        "username already taken": new FieldProblem("username", "That username is taken."),
        "email already registered": new FieldProblem("email", "That email already has an account. Sign in instead."),
        use_google: new FieldProblem("email", google),
        registration_closed: "This server isn't taking new accounts. Ask whoever runs it for an invite.",
      });
    },
    emailConfirmed: async (email, signal) => {
      const password = entering?.password;
      if (!password) throw new Error("Sign in to go on.");
      while (!signal.aborted) {
        await pause(5000, signal);
        // A phone that loses its connection while it waits just asks again.
        const answer = await send("/login", { method: "POST", body: { email, password, waiting: true }, signal }).catch(() => undefined);
        if (answer?.status === 200) break;
        if (answer && answer.status !== 202 && answer.status !== 429 && answer.status < 500) throw refusal(answer, signInWords);
      }
      const result = await signIn(email, password);
      if (typeof result === "string") throw new Error("Your email is confirmed. Sign in to go on.");
      return result;
    },
    signIn,
    secondFactor: async (typed) => {
      await ask("/auth/second-factor", { method: "POST", body: { challenge, code: typed }, says: code(wrongCode) });
      return signedIn();
    },
    googleAvailable: async () => (await ask<{ enabled: boolean }>("/auth/google")).enabled,
    signInWithGoogle: async (turn) => {
      await engine.readyToSignIn(api());
      const answer = await googleSignIn(send, refusal, turn, false);
      if (wantsCode(answer)) return "second_factor";
      if (answer.status !== 200) throw refusal(answer, signInWords);
      return signedIn();
    },
    proveWithGoogle: async (turn) => {
      const answer = await googleSignIn(send, refusal, turn, true);
      if (answer.status !== 200) throw refusal(answer);
      return { googleToken: textOf(field(answer.body, "reauthentication_token")) };
    },
    sendReset: (email) => ask("/auth/forgot-password", { method: "POST", body: { email } }),
    startComputerSignIn: async () => {
      await engine.readyToSignIn(api());
      const name = phoneName();
      const given = await ask<{ id: string; user_code: string; expires_in: number }>("/auth/device", { method: "POST", body: { name, client: "mobile" } });
      asking = given.id;
      return { code: given.user_code, expiresAt: Date.now() + given.expires_in * 1000 };
    },
    computerSignInApproved: async (_, signal) => {
      const result = await engine.approval(api(), asking, 15 * 60, signal);
      if (result !== "approved") throw new Error("This code has ended, or was refused.");
      return signedIn();
    },
    signOut: leave,
    stopConfirming: () => waitingToConfirm?.abort(),
    registerKeys: async () => void (await introduce()),
    signOutOther: async (server, id) => void (await engine.signOut(apiOf(server), id).catch(() => undefined)),
    dropNotifications: async (server, id) => {
      const answer = await engine.request(apiOf(server), "/me/sessions/current/push", { method: "DELETE", account: id, seconds: 5 }).catch(() => undefined);
      // A session that has ended gets none either.
      return Boolean(answer && (answer.ended || answer.status < 300 || answer.status === 404));
    },
    checkServer: async (address) => {
      const answer = await engine.request(apiOf(address), "/health", { seconds: 10 }).catch(() => undefined);
      if (!answer) throw new Error("Nothing answers at this address. Check it, and your connection.");
      if (!field(answer.body, "checks")) throw new Error("There is no Misty server at this address.");
    },

    account,
    status: async () => {
      const { chosen, custom_text = "", custom_emoji, custom_expires_at } = await ask<Chosen>("/me/status");
      return { showing: chosen, text: custom_text, emoji: custom_emoji || undefined, clearsAt: custom_expires_at ? time(custom_expires_at) : undefined };
    },
    needs: async () => {
      const [mine, machines] = await Promise.all([spaces(), computers()]);
      return [...(mine.length ? [] : (["space"] satisfies SetupStep[])), ...(machines.length ? [] : (["computer"] satisfies SetupStep[]))];
    },

    rename: async (username) => {
      await ask("/me/username", { method: "PUT", body: { username }, says: { "username already taken": "That username is taken." } });
      return account();
    },
    setPicture: async (uri) => {
      if (uri) await ask("/me/avatar", { method: "PUT", picture: await cut(uri, 512, 512), seconds: 60 });
      else await ask("/me/avatar", { method: "DELETE" });
      return account();
    },
    setBanner: async (uri) => {
      if (uri) await ask("/me/banner", { method: "PUT", picture: await cut(uri, 1500, 500), seconds: 60 });
      else await ask("/me/banner", { method: "DELETE" });
      return account();
    },
    setOutline: async (outline) => {
      await ask("/me/avatar/decoration", { method: "PUT", body: outline ? { outline } : {} });
      return account();
    },
    setStatus: async ({ showing, text, emoji = "", clearsAt }, was) => {
      const worded = text !== was.text || emoji !== (was.emoji ?? "") || clearsAt !== was.clearsAt;
      const fields = ["chosen", ...(worded ? ["custom_text", "custom_emoji", "custom_expires_at"] : [])];
      const body = { chosen: showing, custom_text: text, custom_emoji: emoji, custom_expires_at: clearsAt ? new Date(clearsAt).toISOString() : null };
      await ask(`/me/status?fields=${fields.join(",")}`, { method: "PUT", body });
    },
    changePassword: (now, next) =>
      ask("/me/password", {
        method: "PUT",
        body: { current_password: now, new_password: next },
        says: { "invalid credentials": "Your current password is incorrect." },
      }),
    startTwoFactor: async (proof) => {
      const { secret, uri } = await ask<{ secret: string; uri: string }>("/me/second-factor", { method: "POST", body: proven(proof), says: { ...badProof, second_factor_on: "Two-factor is already on." } });
      return { secret, url: uri };
    },
    confirmTwoFactor: async (typed) => {
      const { backup_codes, signed_out = 0 } = await ask<{ backup_codes: string[]; signed_out?: number }>("/me/second-factor/confirm", { method: "POST", body: { code: typed }, says: code(wrongCode) });
      return { codes: backup_codes, signedOut: signed_out };
    },
    newBackupCodes: async (typed) =>
      (await ask<{ backup_codes: string[] }>("/me/second-factor/backup-codes", { method: "POST", body: { code: typed }, says: code(wrongCode) })).backup_codes,
    stopTwoFactor: (typed, proof) => ask("/me/second-factor", { method: "DELETE", body: { code: typed, ...proven(proof) }, says: { ...code(wrongCode), ...badProof } }),
    sessions: async () =>
      (await ask<{ sessions: ServerSession[] }>("/me/sessions")).sessions.map((item) => ({
        id: item.id,
        name: item.name,
        platform: (item.platform || "web") as Session["platform"],
        version: item.app_version || undefined,
        commandLine: item.client === "cli",
        deviceId: item.device_id || undefined,
        lastUsedAt: time(item.last_used_at),
        current: item.current,
      })),
    // Already gone is as good as ended.
    endSession: async (id) => {
      const answer = await send(`/me/sessions/${encodeURIComponent(id)}`, { method: "DELETE" });
      if (answer.status >= 300 && answer.status !== 404) throw refusal(answer);
    },
    endOtherSessions: () => ask("/me/sessions/sign-out-others", { method: "POST" }),
    signInRequest: async (typed) => {
      const unknown = "That code isn't in use. Check it, or make a new one.";
      const { name } = await ask<{ name: string }>(`/auth/device/lookup?code=${encodeURIComponent(typed)}`, { says: { not_found: unknown, invalid_request: unknown } });
      return { code: typed, device: name || "A device without a name" };
    },
    answerSignIn: (typed, approve) =>
      ask(`/auth/device/${approve ? "approve" : "refuse"}`, { method: "POST", body: { user_code: typed }, says: { not_found: "That code has ended. Make a new one on the other device." } }),
    blocked: async () => {
      const { blocked } = await ask<{ blocked: { user_id: string; username: string; avatar_version: number }[] }>("/blocks");
      return Promise.all(
        blocked.map(async ({ user_id: id, username, avatar_version }) => ({ id, username, picture: await picture(id, avatar_version, `/people/${encodeURIComponent(id)}/avatar`) })),
      );
    },
    block: (id) => ask(`/blocks/${encodeURIComponent(id)}`, { method: "PUT" }),
    unblock: (id) => ask(`/blocks/${encodeURIComponent(id)}`, { method: "DELETE" }),
    mayNotify: async () => {
      const answer = await engine.mayNotify();
      if (answer === "granted") void takeNotifications().catch(() => undefined);
      return answer;
    },
    askToNotify: async () => {
      const answer = await engine.askToNotify();
      if (answer === "granted") void takeNotifications().catch(() => undefined);
      return answer;
    },
    exportData: async (proof) => {
      const data = await ask("/me/export", {
        method: "POST",
        body: proven(proof),
        seconds: 5 * 60,
        says: { ...badProof, account_export_assets_unavailable: "Your files can't be exported from this server right now. Try again later." },
      });
      return JSON.stringify(data, null, 2);
    },
    ownedSpaces: async () => (await spaces()).filter((space) => space.role === "owner" && space.member_count > 1).map(({ id, name }) => ({ id, name })),
    deleteAccount: async (proof) => {
      const answer = await send("/me/deletion", { method: "POST", body: { ...proven(proof), confirmation: "DELETE" }, seconds: 60 });
      if (answer.status >= 300) {
        const held = field(answer.body, "spaces");
        const names = Array.isArray(held) ? held.map((space: unknown) => textOf(field(space, "name"))).filter(Boolean).join(", ") : "";
        throw refusal(answer, {
          ...badProof,
          account_deletion_already_pending: "This account is already being deleted.",
          account_deletion_space_ownership: `Hand over or delete the Spaces you own first${names ? `: ${names}` : ""}.`,
        });
      }
      await leave();
      return time(textOf(field(field(answer.body, "request"), "purge_after")));
    },
    serverAlerts: async () => {
      const { alerts } = await ask<{ alerts: { probe: string; title: string; detail: string; opened_at: string }[] | null }>("/server/alerts");
      return (alerts ?? []).map(({ probe, title, detail, opened_at }) => ({ probe, title, detail, openedAt: opened_at }));
    },
    websitePage: async (path) => {
      const once = await ask<{ code: string }>("/me/web-handoff", { method: "POST" }).then(({ code: given }) => given, () => "");
      // Without a code the page asks the person to sign in there.
      return once ? `${website}/continue?next=${encodeURIComponent(path)}#code=${encodeURIComponent(once)}` : `${website}${path}`;
    },

    createSpace: async (name, once) => {
      await ask("/spaces", {
        method: "POST",
        body: { name },
        once,
        says: { invalid_request: "Choose another name.", spaces_limit_reached: "You have as many Spaces as your account can hold.", space_ownership_limit_reached: "You own as many Spaces as your account can." },
      });
    },
    invite: async (token) => {
      const found = await ask<{ space_name: string; inviter_name: string; member_count: number }>(`/space-invitations/${encodeURIComponent(token)}`, {
        says: { not_found: deadInvite, invite_expired: deadInvite },
      });
      return { token, spaceName: found.space_name, invitedBy: found.inviter_name, people: found.member_count };
    },
    join: async (token) => {
      const joined = await ask(`/space-invitations/${encodeURIComponent(token)}`, {
        method: "POST",
        body: { accept: true },
        says: {
          not_found: deadInvite,
          invite_expired: deadInvite,
          forbidden: "This invite is for another email address.",
          space_people_limit_reached: "This Space is full. Ask its owner to make room.",
          second_factor_needed: "This Space asks everyone to use two-factor authentication. Set up Misty first, turn it on under Settings, then open the invite again.",
        },
      });
      return isJoinPending(joined) ? "waits" : "joined";
    },
    computers,
    computerOnline: async (already, signal) => {
      while (!signal.aborted) {
        const fresh = (await computers(signal).catch(() => undefined))?.find((item) => item.online && !already.includes(item.id));
        if (fresh) return fresh.name;
        await pause(4000, signal);
      }
      throw new engine.NoAnswer("aborted");
    },
    makeMain: (id) => ask(`/me/devices/${encodeURIComponent(id)}/main`, { method: "PUT" }),
    removeComputer: (id) => ask(`/me/devices/${encodeURIComponent(id)}`, { method: "DELETE" }),
  };
}
