// These mirror what the server sends about an account, so real data can replace the samples without
// touching a screen. Times are in milliseconds.

export type Account = {
  id: string;
  username: string;
  email: string;
  /** An account made with Google has no password of its own. */
  provider: "misty" | "google";
  /** Where their picture is, if they have one. */
  picture?: string;
  createdAt: number;
  /** Given while the account is closing and can only be read: when it is deleted. */
  deleteAt?: number;
  twoFactor: boolean;
};

export type Showing = "online" | "dnd" | "invisible";
export type Status = {
  showing: Showing;
  text: string;
  /** When the text clears by itself. */
  clearsAt?: number;
};

/** One place the account is signed in. */
export type Session = {
  id: string;
  name: string;
  platform: "macos" | "windows" | "linux" | "ios" | "android" | "web";
  /** Misty's version there. A browser has none. */
  version?: string;
  lastUsedAt: number;
  current?: boolean;
};

export type BlockedPerson = { id: string; username: string; picture?: string };

/** A computer on the account, which its agents run on. */
export type AccountComputer = { id: string; name: string; online: boolean; main?: boolean; lastSeenAt: number };

export type NotifyFor = "mentions" | "all" | "off";
/** What iOS lets Misty send. `unasked` means it hasn't put the question yet. */
export type PushPermission = "unasked" | "granted" | "denied";

export type OwnedSpace = { id: string; name: string };
export type Invite = { token: string; spaceName: string; invitedBy: string; people: number };

/** Why nothing else in the app can be opened. */
export type Stop = "expired" | "suspended" | "update" | "unreachable";

/** What is left to set up after signing in. Each shows only if it is needed. */
export type SetupStep = "space" | "computer" | "notifications";

/** Asked for on another device to let it in. */
export type SignInRequest = { code: string; device: string };

/** A refusal that is about one thing the person typed, to be shown beside it. */
export class FieldProblem extends Error {
  constructor(
    readonly field: "username" | "email",
    message: string,
  ) {
    super(message);
  }
}

/**
 * Everything the account pages ask of the server. A refusal is thrown as an `Error` whose message can
 * be shown as it is.
 */
export type AccountClient = {
  register: (input: { username: string; email: string; password: string }) => Promise<Account | "confirm_email">;
  /** Resolves once the link in the email has been opened. */
  emailConfirmed: (email: string, signal: AbortSignal) => Promise<Account>;
  signIn: (email: string, password: string) => Promise<Account | "second_factor" | "confirm_email">;
  secondFactor: (code: string) => Promise<Account>;
  sendReset: (email: string) => Promise<void>;
  /** A code to type on a computer that is signed in. */
  startComputerSignIn: () => Promise<{ code: string; expiresAt: number }>;
  computerSignInApproved: (code: string, signal: AbortSignal) => Promise<Account>;
  /** Never fails: this phone forgets the account even if the server can't be told within 5 seconds, as on the desktop. */
  signOut: () => Promise<void>;
  checkServer: (address: string) => Promise<void>;

  account: () => Promise<Account>;
  status: () => Promise<Status>;
  /** What the account still lacks. */
  needs: () => Promise<SetupStep[]>;

  rename: (username: string) => Promise<Account>;
  setPicture: (uri?: string) => Promise<Account>;
  setStatus: (status: Status, was: Status) => Promise<void>;
  changePassword: (now: string, next: string) => Promise<void>;
  startTwoFactor: () => Promise<{ secret: string; url: string }>;
  /** Turns it on, and gives the backup codes. They are never given again. */
  confirmTwoFactor: (code: string) => Promise<string[]>;
  newBackupCodes: (code: string) => Promise<string[]>;
  stopTwoFactor: (code: string) => Promise<void>;
  sessions: () => Promise<Session[]>;
  endSession: (id: string) => Promise<void>;
  endOtherSessions: () => Promise<void>;
  signInRequest: (code: string) => Promise<SignInRequest>;
  answerSignIn: (code: string, approve: boolean) => Promise<void>;
  blocked: () => Promise<BlockedPerson[]>;
  unblock: (id: string) => Promise<void>;
  setNotifyFor: (value: NotifyFor) => Promise<void>;
  mayNotify: () => Promise<PushPermission>;
  askToNotify: () => Promise<PushPermission>;
  /** Everything the server holds about the account, as text to save. */
  exportData: (password: string) => Promise<string>;
  /** The Spaces of theirs that other people are in. */
  ownedSpaces: () => Promise<OwnedSpace[]>;
  /** Signs out everywhere and starts the 30 days, which can't be stopped. Gives when they end. */
  deleteAccount: (password: string) => Promise<number>;

  /** `once` names this Space, so trying again after a lost answer doesn't make a second. */
  createSpace: (name: string, once: string) => Promise<void>;
  invite: (token: string) => Promise<Invite>;
  join: (token: string) => Promise<void>;
  computers: () => Promise<AccountComputer[]>;
  /** Resolves with a computer's name as soon as one comes online that isn't among `already`. */
  computerOnline: (already: string[], signal: AbortSignal) => Promise<string>;
  makeMain: (id: string) => Promise<void>;
  removeComputer: (id: string) => Promise<void>;
};
