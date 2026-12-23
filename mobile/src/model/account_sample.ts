import { FieldProblem, type Account, type AccountClient, type BlockedPerson, type NotifyFor, type PushPermission, type Session, type Status } from "./account_types";
import { useStore } from "./store";

// An invented account, to show each state of a page without a server. Only development builds use it.

const minute = 60_000;
const day = 24 * 60 * minute;
const now = Date.now();

/** How the pretend server behaves. The Sample sheet changes it, to show each state of a page. */
export const pretend = { slow: false, fails: false, empty: false, ownsSpaces: false };

export const account: Account = {
  id: "me",
  username: "mira_chen",
  email: "mira@example.com",
  provider: "misty",
  createdAt: new Date(2026, 8, 14).getTime(),
  twoFactor: false,
};
export const status: Status = { showing: "online", text: "" };
export const notifyFor: NotifyFor = "mentions";
export const push: PushPermission = "granted";

let sessions: Session[] = [
  { id: "phone", name: "Mira's iPhone", platform: "ios", version: "0.1.0", lastUsedAt: now, current: true },
  { id: "mbp", name: "MacBook Pro", platform: "macos", version: "0.9.2", lastUsedAt: now - 4 * minute },
  { id: "mini", name: "Mac mini", platform: "macos", version: "0.9.2", lastUsedAt: now - 3 * 60 * minute },
  { id: "web", name: "", platform: "web", lastUsedAt: now - 6 * day },
];
let blocked: BlockedPerson[] = [
  { id: "dropship", username: "dropship_deals" },
  { id: "kai", username: "kai_r" },
];

const wait = (time: number) => new Promise<void>((done) => setTimeout(done, time));
/** Answers after about as long as a server takes. */
async function answer<Value>(value: Value | (() => Value)) {
  await wait(pretend.slow ? 4000 : 500);
  if (pretend.fails) throw new Error("Misty can't be reached. Check your connection and try again.");
  return typeof value === "function" ? (value as () => Value)() : value;
}
/** Resolves after a while, unless the page it is for has closed. */
const later = <Value>(time: number, value: Value, signal: AbortSignal) =>
  new Promise<Value>((done) => {
    const timer = setTimeout(() => done(value), time);
    signal.addEventListener("abort", () => clearTimeout(timer));
  });
const refuse = (message: string) => () => {
  throw new Error(message);
};
/** Any six digits work except all zeros, and any backup code. */
const wrong = (code: string) => code === "000000";
const badCode = "That code didn't work. Check it and try again.";
const backupCodes = ["4F7K-Q2MX", "9TRC-WB6H", "J3VN-8PDY", "X5GL-R7ZK", "C8HQ-2NTF", "M6WB-J4XR", "P9DK-V3GC", "T2YF-H8LM"];

let mine = account;
/** They have just made the account, so there is a Space to make and a computer to connect. */
let isNew = false;
/** iOS keeps its answer about notifications. The sample asks again, so the page that asks can be seen. */
let asked = true;
const change = (next: Partial<Account>) => (mine = { ...mine, ...next });

/**
 * Stands in for the server. These show the other ways a page can go:
 * - the password `wrong` is refused, and `google@example.com` belongs to a Google account
 * - `twofactor@example.com` asks for a code, and `new@example.com` hasn't confirmed its email
 * - `used@example.com` already has an account
 * - the username `taken` and the code 000000 are refused, as is an invite with `expired` in it
 */
export const sampleClient: AccountClient = {
  register: ({ username, email }) =>
    answer(() => {
      if (username === "taken") throw new FieldProblem("username", "That username is taken.");
      if (email.startsWith("used@")) throw new FieldProblem("email", "That email already has an account. Sign in instead.");
      change({ username, email, createdAt: Date.now(), picture: undefined, twoFactor: false, deleteAt: undefined });
      isNew = true;
      return "confirm_email" as const;
    }),
  emailConfirmed: (email, signal) => later(7000, change({ email }), signal),
  signIn: (email, password) => {
    if (password === "wrong") return answer(refuse("Email or password is incorrect."));
    if (email.startsWith("google@"))
      return answer(refuse("This account signs in with Google. Sign in with your computer instead."));
    if (email.startsWith("twofactor@")) return answer("second_factor" as const);
    if (email.startsWith("new@")) return answer("confirm_email" as const);
    return answer(() => change({ email }));
  },
  secondFactor: (code) => answer(() => (wrong(code) ? refuse(badCode)() : change({ twoFactor: true }))),
  sendReset: () => answer(undefined),
  startComputerSignIn: () => answer(() => ({ code: "KTRW-HZQP", expiresAt: Date.now() + 10 * minute })),
  computerSignInApproved: (_, signal) => later(9000, mine, signal),
  signOut: async () => {
    asked = false;
    await wait(pretend.slow ? 4000 : 500);
  },
  checkServer: (address) => answer(address.includes("wrong") ? refuse("There is no Misty server at this address.") : undefined),

  account: () => answer(() => mine),
  status: () => answer(status),
  needs: () =>
    answer(() => {
      const steps = isNew ? (["space", "computer"] as const) : [];
      isNew = false;
      return [...steps];
    }),

  rename: (username) => answer(username === "taken" ? refuse("That username is taken.") : () => change({ username })),
  setPicture: (picture) => answer(() => change({ picture })),
  setStatus: () => answer(undefined),
  changePassword: (current) => answer(current === "wrong" ? refuse("Your current password is incorrect.") : undefined),
  startTwoFactor: () => answer({ secret: "JBSWY3DPEHPK3PXP", url: "otpauth://totp/Misty:sample?secret=JBSWY3DPEHPK3PXP&issuer=Misty" }),
  confirmTwoFactor: (code) => answer(wrong(code) ? refuse(badCode) : () => (change({ twoFactor: true }), backupCodes)),
  newBackupCodes: (code) => answer(wrong(code) ? refuse(badCode) : backupCodes),
  stopTwoFactor: (code) => answer(wrong(code) ? refuse(badCode) : () => void change({ twoFactor: false })),
  sessions: () => answer(() => (pretend.empty ? sessions.filter((item) => item.current) : sessions)),
  endSession: (id) => answer(() => void (sessions = sessions.filter((item) => item.id !== id))),
  endOtherSessions: () => answer(() => void (sessions = sessions.filter((item) => item.current))),
  signInRequest: (code) =>
    answer(code === "BBBB-BBBB" ? refuse("That code isn't in use. Check it, or make a new one.") : { code, device: "Windows PC" }),
  answerSignIn: () => answer(undefined),
  blocked: () => answer(() => (pretend.empty ? [] : blocked)),
  unblock: (id) => answer(() => void (blocked = blocked.filter((item) => item.id !== id))),
  setNotifyFor: () => answer(undefined),
  mayNotify: async () => (asked ? "granted" : "unasked"),
  askToNotify: async () => {
    asked = true;
    return "granted";
  },
  exportData: (password) => answer(password === "wrong" ? refuse("Your password is incorrect.") : () => JSON.stringify({ account: mine }, null, 2)),
  ownedSpaces: () => answer(pretend.ownsSpaces ? [{ id: "harbor", name: "Harbor Goods" }] : []),
  deleteAccount: (password) =>
    answer(password === "wrong" ? refuse("Your password is incorrect.") : () => Date.now() + 30 * day),

  createSpace: () => answer(undefined),
  invite: (token) =>
    answer(token.includes("expired") ? refuse("This invite no longer works. Ask for a new one.") : { token, spaceName: "Harbor Goods", invitedBy: "Ana Ruiz", people: 11 }),
  join: () => answer(undefined),
  computers: () =>
    answer(() => (pretend.empty ? [] : useStore.getState().computers.map(({ id, name, online, main }) => ({ id, name, online, main, lastSeenAt: now - 3 * 60 * minute })))),
  computerOnline: (_, signal) => later(12_000, "MacBook Pro", signal),
  makeMain: (id) => answer(() => useStore.getState().makeMain(id)),
  removeComputer: (id) => answer(() => useStore.getState().removeComputer(id)),
};
