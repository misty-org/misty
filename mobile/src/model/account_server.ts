import { Directory, File, Paths } from "expo-file-system";
import { Platform } from "react-native";
import * as engine from "../../modules/session";
import { FieldProblem, type Account, type AccountClient, type AccountComputer, type Session, type SetupStep, type Status, type Stop } from "./account_types";
import { exported } from "./account_saved";
import { apiOf } from "./servers";

// The account pages' requests to a real server. The engine in `modules/session` sends them: it holds the
// key and the tokens, and this only sees what comes back.

const unreachable = "Misty can't be reached. Check your connection and try again.";
const wrongCode = "That code didn't work. Check it and try again.";
const deadInvite = "This invite no longer works. Ask for a new one.";
const google = "This account signs in with Google. Sign in with your computer instead.";

/** What a refusal is called by, a code or the server's own words, and what to say instead. */
type Says = Record<string, string | Error>;
const always: Says = {
  account_closing: "Your account is closing, so it can only be read.",
  content_not_allowed: "That can't be used here. Try something else.",
  device_limit_reached: "Your account is on as many devices as it can be. Remove one, then try again.",
};

/** The server can't be reached, rather than having said no. */
export class Unreachable extends Error {
  constructor() {
    super(unreachable);
  }
}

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
  created_at: string;
  delete_at?: string | null;
  second_factor: boolean;
};
type Device = { id: string; name: string; platform: string; main: boolean; last_seen_at: string; online: boolean };
type ServerSession = { id: string; name: string; platform: string; app_version: string; last_used_at: string; current: boolean };
type ServerSpace = { id: string; name: string; role: string; is_personal: boolean; member_count: number };
type Chosen = { chosen: Status["showing"]; custom_text?: string; custom_expires_at?: string | null };

const pictures = new Directory(Paths.cache, "people");
const computerPlatforms = ["macos", "windows", "linux"];

type Wiring = {
  /** Where the chosen server's API is. */
  api: () => string;
  /** Nothing else can be done with this account until that changes. */
  stopped: (stop: Stop) => void;
};

export function serverClient({ api, stopped }: Wiring): AccountClient {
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
    const words = textOf(field(body, "message")) || (typeof body === "string" && /^[^<{]{8,200}$/.test(body) ? body : "");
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

  /** A person's picture, kept on this phone. Without one, or if it can't be had, they get their initial. */
  /** Ends the session, and takes what the account kept in files off this phone. */
  async function leave() {
    // If the server can't be told, it would go on sending this phone what the account gets.
    engine.stopNotifying();
    await engine.signOut(api()).catch(() => undefined);
    if (pictures.exists) pictures.delete();
    if (exported.exists) exported.delete();
  }

  async function picture(id: string, version: number, path: string) {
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
      createdAt: time(me.created_at),
      deleteAt: me.delete_at ? time(me.delete_at) : undefined,
      twoFactor: me.second_factor,
    };
  }

  async function signedIn() {
    const me = await account();
    entering = undefined;
    challenge = "";
    return me;
  }

  const signInWords: Says = {
    "invalid credentials": "Email or password is incorrect.",
    use_google: google,
  };
  const signIn: AccountClient["signIn"] = async (email, password) => {
    entering = { email, password };
    const answer = await send("/login", { method: "POST", body: { email, password } });
    if (answer.status === 200) return signedIn();
    const code = field(answer.body, "code");
    if (code === "email_not_confirmed") return "confirm_email";
    if (code !== "second_factor_required") throw refusal(answer, signInWords);
    challenge = textOf(field(answer.body, "challenge"));
    return "second_factor";
  };

  const spaces = async () => (await ask<{ spaces: ServerSpace[] }>("/spaces")).spaces.filter((space) => !space.is_personal);
  const computers = async (signal?: AbortSignal): Promise<AccountComputer[]> =>
    (await ask<{ devices: Device[] }>("/me/devices", { signal })).devices
      .filter((device) => computerPlatforms.includes(device.platform))
      .map(({ id, name, online, main, last_seen_at }) => ({ id, name: name || "Computer", online, main, lastSeenAt: time(last_seen_at) }))
      // The main one first, then the ones that can take work now.
      .sort((a, b) => Number(b.main) - Number(a.main) || Number(b.online) - Number(a.online) || b.lastSeenAt - a.lastSeenAt);

  /** Tells the server where to send this phone's notifications. Apple can change the address, so it is told again as Misty opens. */
  async function takeNotifications() {
    const address = await engine.pushAddress();
    if (address) await ask("/me/sessions/current/push", { method: "PUT", body: { kind: "apns", ...address } });
  }

  const code = (says: string): Says => ({ wrong_code: says, second_factor_expired: "That took too long. Sign in again.", second_factor_off: "Two-factor is already off." });
  const badPassword = "Your password is incorrect.";

  return {
    register: async ({ username, email, password }) => {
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
    sendReset: (email) => ask("/auth/forgot-password", { method: "POST", body: { email } }),
    startComputerSignIn: async () => {
      const name = Platform.OS === "ios" && Platform.isPad ? "iPad" : "iPhone";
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
    checkServer: async (address) => {
      const answer = await engine.request(apiOf(address), "/health", { seconds: 10 }).catch(() => undefined);
      if (!answer) throw new Error("Nothing answers at this address. Check it, and your connection.");
      if (!field(answer.body, "checks")) throw new Error("There is no Misty server at this address.");
    },

    account,
    status: async () => {
      const { chosen, custom_text = "", custom_expires_at } = await ask<Chosen>("/me/status");
      return { showing: chosen, text: custom_text, clearsAt: custom_expires_at ? time(custom_expires_at) : undefined };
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
      if (uri) {
        const square = new File(Paths.cache, "picture.png");
        await engine.squarePicture(uri, square.uri, 512);
        await ask("/me/avatar", { method: "PUT", picture: square.uri, seconds: 60 });
      } else await ask("/me/avatar", { method: "DELETE" });
      return account();
    },
    setStatus: async ({ showing, text, clearsAt }, was) => {
      // An emoji set on a computer stays until the text beside it goes.
      const worded = text !== was.text || clearsAt !== was.clearsAt;
      const fields = ["chosen", ...(worded ? ["custom_text", "custom_expires_at"] : []), ...(worded && !text ? ["custom_emoji"] : [])];
      const body = { chosen: showing, custom_text: text, custom_expires_at: clearsAt ? new Date(clearsAt).toISOString() : null };
      await ask(`/me/status?fields=${fields.join(",")}`, { method: "PUT", body });
    },
    changePassword: (now, next) =>
      ask("/me/password", {
        method: "PUT",
        body: { current_password: now, new_password: next },
        says: { "invalid credentials": "Your current password is incorrect." },
      }),
    startTwoFactor: async () => {
      const { secret, uri } = await ask<{ secret: string; uri: string }>("/me/second-factor", { method: "POST", says: { second_factor_on: "Two-factor is already on." } });
      return { secret, url: uri };
    },
    confirmTwoFactor: async (typed) =>
      (await ask<{ backup_codes: string[] }>("/me/second-factor/confirm", { method: "POST", body: { code: typed }, says: code(wrongCode) })).backup_codes,
    newBackupCodes: async (typed) =>
      (await ask<{ backup_codes: string[] }>("/me/second-factor/backup-codes", { method: "POST", body: { code: typed }, says: code(wrongCode) })).backup_codes,
    stopTwoFactor: (typed) => ask("/me/second-factor", { method: "DELETE", body: { code: typed }, says: code(wrongCode) }),
    sessions: async () =>
      (await ask<{ sessions: ServerSession[] }>("/me/sessions")).sessions.map((item) => ({
        id: item.id,
        name: item.name,
        platform: (item.platform || "web") as Session["platform"],
        version: item.app_version || undefined,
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
    unblock: (id) => ask(`/blocks/${encodeURIComponent(id)}`, { method: "DELETE" }),
    setNotifyFor: (value) => ask("/me/sessions/current/push/filter", { method: "PUT", body: { spaces: value, muted: [] } }),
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
    exportData: async (password) => {
      const data = await ask("/me/export", {
        method: "POST",
        body: { password },
        seconds: 5 * 60,
        says: { account_reauthentication_failed: badPassword, account_export_assets_unavailable: "Your files can't be exported from this server right now. Try again later." },
      });
      return JSON.stringify(data, null, 2);
    },
    ownedSpaces: async () => (await spaces()).filter((space) => space.role === "owner" && space.member_count > 1).map(({ id, name }) => ({ id, name })),
    deleteAccount: async (password) => {
      const { request } = await ask<{ request: { purge_after: string } }>("/me/deletion", {
        method: "POST",
        body: { password, confirmation: "DELETE" },
        seconds: 60,
        says: { account_reauthentication_failed: badPassword, account_deletion_already_pending: "This account is already being deleted." },
      });
      await leave();
      return time(request.purge_after);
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
    join: (token) =>
      ask(`/space-invitations/${encodeURIComponent(token)}`, {
        method: "POST",
        body: { accept: true },
        says: { not_found: deadInvite, invite_expired: deadInvite, forbidden: "This invite is for another email address.", space_people_limit_reached: "This Space is full. Ask its owner to make room." },
      }),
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
