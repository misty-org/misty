// Account shapes mirrored from the server API. Times are in milliseconds.

export type Account = {
  id: string;
  username: string;
  email: string;
  /** An account made with Google has no password of its own. */
  provider: "misty" | "google";
  /** Where their picture is, if they have one. */
  picture?: string;
  /** A color around their picture, as `#rrggbb`. */
  outline?: string;
  /** The wide picture at the top of their profile. */
  banner?: string;
  createdAt: number;
  /** Given while the account is closing and can only be read: when it is deleted. */
  deleteAt?: number;
  twoFactor: boolean;
  /** They run the server, so it tells them what is wrong with it. */
  runsServer?: boolean;
};

export type Showing = "online" | "dnd" | "invisible";
export type Status = {
  showing: Showing;
  text: string;
  emoji?: string;
  /** When the text and the emoji clear by themselves. */
  clearsAt?: number;
};

/** One place the account is signed in. */
export type Session = {
  id: string;
  name: string;
  platform: "macos" | "windows" | "linux" | "ios" | "android" | "web";
  /** Misty's version there. A browser has none. */
  version?: string;
  /** A terminal, rather than one of the apps. */
  commandLine?: boolean;
  /** The device it is on. One device can hold several. */
  deviceId?: string;
  lastUsedAt: number;
  current?: boolean;
};

export type BlockedPerson = { id: string; username: string; picture?: string };

/** A computer on the account, which its agents run on. */
export type AccountComputer = { id: string; name: string; online: boolean; main?: boolean; lastSeenAt: number };

/** What iOS lets Misty send. `unasked` means it hasn't put the question yet. */
export type PushPermission = "unasked" | "granted" | "denied";

export type OwnedSpace = { id: string; name: string };
export type Invite = { token: string; spaceName: string; invitedBy: string; people: number };

/** Why nothing else in the app can be opened. */
export type Stop = "expired" | "suspended" | "update" | "unreachable";

/** What is left to set up after signing in. Each shows only if it is needed. */
export type SetupStep = "space" | "computer" | "notifications";

/** That the person who is signed in is the one asking: their password, or a proof that Google gave. */
export type Proof = { password: string } | { googleToken: string };

/** A sign-in on Google's own page, over the app. */
export type GoogleTurn = {
  /** Gives it up. */
  signal: AbortSignal;
  /** The page is done, and shows a code that has to come here. Most phones bring it by themselves. */
  onAwaitingCode: () => void;
};

/** Something the server found wrong with itself, for whoever runs it. */
export type ServerAlert = { probe: string; title: string; detail: string; openedAt: string };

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

/** A Space lets in only people with two-factor on, and this person has it off. */
export class SecondFactorNeeded extends Error {}

/**
 * Everything the account pages ask of the server. A refusal is thrown as an `Error` whose message can
 * be shown as it is.
 */
/** A phone that signed in, and waits for another device of the account to confirm it. */
export type Confirming = { code: string; expiresAt: number };

export type AccountClient = {
  register: (input: { username: string; email: string; password: string }) => Promise<Account | "confirm_email">;
  /** Resolves once the link in the email has been opened. */
  emailConfirmed: (email: string, signal: AbortSignal) => Promise<Account>;
  signIn: (email: string, password: string) => Promise<Account | "second_factor" | "confirm_email">;
  secondFactor: (code: string) => Promise<Account>;
  /** Whether this server lets people in with Google. */
  googleAvailable: () => Promise<boolean>;
  signInWithGoogle: (turn: GoogleTurn) => Promise<Account | "second_factor">;
  /** Has the person who is signed in show Google who they are, for what needs a proof. */
  proveWithGoogle: (turn: GoogleTurn) => Promise<Proof>;
  sendReset: (email: string) => Promise<void>;
  /** A code to type on a computer that is signed in. */
  startComputerSignIn: () => Promise<{ code: string; expiresAt: number }>;
  computerSignInApproved: (code: string, signal: AbortSignal) => Promise<Account>;
  /** Never fails: this phone forgets the account even if the server can't be told within 5 seconds, as on the desktop. */
  signOut: () => Promise<void>;
  /** Gives up on a sign-in that waits for another device to confirm this phone. */
  stopConfirming: () => void;
  /** Tells the server which keys this phone signs with. A confirmed device does it once, and again changes nothing. */
  registerKeys: () => Promise<void>;
  /** Ends the session of an account that isn't open, on its own server. */
  signOutOther: (server: string, id: string) => Promise<void>;
  /** Tells an account's server to send this phone nothing more. Answers whether it heard. */
  dropNotifications: (server: string, id: string) => Promise<boolean>;
  checkServer: (address: string) => Promise<void>;

  account: () => Promise<Account>;
  status: () => Promise<Status>;
  /** What the account still lacks. */
  needs: () => Promise<SetupStep[]>;

  rename: (username: string) => Promise<Account>;
  setPicture: (uri?: string) => Promise<Account>;
  /** Wider than it is high, three to one. */
  setBanner: (uri?: string) => Promise<Account>;
  setOutline: (color?: string) => Promise<Account>;
  setStatus: (status: Status, was: Status) => Promise<void>;
  changePassword: (now: string, next: string) => Promise<void>;
  startTwoFactor: (proof: Proof) => Promise<{ secret: string; url: string }>;
  /** Turns it on, and gives the backup codes. They are never given again. Other sessions end, since they never gave a code. */
  confirmTwoFactor: (code: string) => Promise<{ codes: string[]; signedOut: number }>;
  newBackupCodes: (code: string) => Promise<string[]>;
  stopTwoFactor: (code: string, proof: Proof) => Promise<void>;
  sessions: () => Promise<Session[]>;
  endSession: (id: string) => Promise<void>;
  endOtherSessions: () => Promise<void>;
  signInRequest: (code: string) => Promise<SignInRequest>;
  answerSignIn: (code: string, approve: boolean) => Promise<void>;
  blocked: () => Promise<BlockedPerson[]>;
  block: (id: string) => Promise<void>;
  unblock: (id: string) => Promise<void>;
  mayNotify: () => Promise<PushPermission>;
  askToNotify: () => Promise<PushPermission>;
  /** Everything the server holds about the account, as text to save. */
  exportData: (proof: Proof) => Promise<string>;
  /** The Spaces of theirs that other people are in. */
  ownedSpaces: () => Promise<OwnedSpace[]>;
  /** Signs out everywhere and starts the 30 days, which can't be stopped. Gives when they end. */
  deleteAccount: (proof: Proof) => Promise<number>;
  /** What is wrong with the server, for whoever runs it. */
  serverAlerts: () => Promise<ServerAlert[]>;
  /** The address of a page of Misty's website that opens signed in. It works once, for a moment. */
  websitePage: (path: string) => Promise<string>;

  /** `once` names this Space, so trying again after a lost answer doesn't make a second. */
  createSpace: (name: string, once: string) => Promise<void>;
  invite: (token: string) => Promise<Invite>;
  /** Someone may still have to let them in. */
  join: (token: string) => Promise<"joined" | "waits">;
  computers: () => Promise<AccountComputer[]>;
  /** Resolves with a computer's name as soon as one comes online that isn't among `already`. */
  computerOnline: (already: string[], signal: AbortSignal) => Promise<string>;
  makeMain: (id: string) => Promise<void>;
  removeComputer: (id: string) => Promise<void>;
};
