import type { IssueStateFilter } from "@misty/work/git/issue_list";
import type { DiffSource, PullRequestFilter } from "@misty/work/git/repository_requests";
import type { NativeStackNavigationProp } from "@react-navigation/native-stack";
import type { Step } from "@/places/file_words";
import type { PhoneFile } from "@/places/source";

/** The pages pushed over the app's tabs, and what each needs. */
export type Pages = {
  Home: undefined;
  Conversation: { id: string };
  /** How a Bot is set up and what it does. Its thread is a conversation. */
  Bot: { id: string };
  /** Left out for a new Bot. */
  BotEditor: { id: string } | undefined;
  /** What a Bot runs in a workspace on one of the owner's devices. */
  DeviceWork: { id: string };
  /** What a conversation's agent did and used. */
  Overview: { id: string };
  /** The workspaces of every computer. */
  Workspaces: undefined;
  /** `problem` is what went wrong while it was made. */
  Workspace: { id: string; problem?: string };
  AddWorkspace: { computerId?: string } | undefined;
  /** Another checkout of a workspace's repository. `branch` and `base` are what it starts with, such as for an issue. */
  NewWorktree: { workspaceId: string; branch?: string; base?: string };
  /** A folder of a workspace, by its place in it. The workspace's own is "". */
  Folder: { workspaceId: string; path: string };
  WorkspaceFile: { workspaceId: string; path: string; line?: number };
  /** A shell in a workspace, on its computer. */
  Terminal: { workspaceId: string };
  /** What is changed in a workspace and not committed yet. */
  Changes: { workspaceId: string };
  /** One file's changes, in a workspace's repository or as a turn recorded them. */
  Diff: { path: string } & ({ workspaceId: string; source: DiffSource } | { conversationId: string; runId: string });
  Conflict: { workspaceId: string; path: string };
  Commits: { workspaceId: string };
  Commit: { workspaceId: string; sha: string };
  PullRequests: { workspaceId: string };
  PullRequest: { workspaceId: string; number: number; filter: PullRequestFilter };
  /** What a check's jobs printed, for the revision that was looked at. */
  Check: { workspaceId: string; number: number; url: string; headSha: string; name: string; checkUrl: string; open: boolean };
  /** The issues of a workspace's repository, where it is kept. */
  Issues: { workspaceId: string };
  Issue: { workspaceId: string; number: number; filter: IssueStateFilter };
  NewIssue: { workspaceId: string };
  /** `messageId` is a message to bring into view. */
  Chat: { id: string; messageId?: string };
  /** The voice call this phone is in. */
  Call: undefined;
  /** The message the thread hangs from. */
  Thread: { id: string; messageId?: string };
  ChatMembers: { id: string };
  ChatMessages: { id: string; kind: "pinned" | "threads" };
  /** A file that went with a message. `uri` is left out while it isn't on this phone. */
  Attachment: { id: string; name: string; size: number; uri?: string };
  /** A Space's settings. */
  Space: { id: string };
  SpacePeople: { id: string };
  SpaceRoles: { id: string };
  SpaceRole: { spaceId: string; roleId: string };
  /** Without `id`, a new one. */
  ChannelEditor: { spaceId: string; id?: string; categoryId?: string };
  ChannelAccess: { spaceId: string; id: string };
  /** Its Space is needed for a task that isn't on a list this phone read. */
  Task: { id: string; spaceId: string };
  /** The projects of every Space, with the ones put away. */
  Projects: undefined;
  NewProject: undefined;
  /** How a project is set up. */
  Project: { id: string };
  ProjectPeople: { id: string };
  ProjectWorkflow: { id: string };
  /** Without `fieldId`, a new one. */
  ProjectField: { id: string; fieldId?: string };
  ProjectTemplate: { id: string; templateId?: string };
  /** A Space's labels. */
  Labels: { spaceId: string };
  /** `version` is an older one to look at. */
  File: { id: string; version?: number };
  /** One of the person's own places in Files, or with a `trail` the last folder of it. */
  Place: { placeId: string; trail?: Step[]; /** Words to start searching the whole place for. */ find?: string };
  /** A file from one of those places. */
  PlacedFile: { placeId: string; file: PhoneFile; trail: Step[] };
  /** Where these files should go. */
  PickFolder: { placeId: string; files: PhoneFile[]; how: "copy" | "move" };
  Settings: undefined;
  /** What may reach the lock screen. */
  Notifications: undefined;
  /** What the owner's agents remember. */
  Memory: undefined;
  /** Left out for something new. */
  MemoryEditor: { id: string } | undefined;
  /** A computer's skills and MCP servers. */
  Extensions: { computerId?: string } | undefined;
  Extension: { computerId: string; id: string };
  ExtensionRepos: { computerId: string };
  /** What is left of the agents' plans on a computer, and what its runs used. */
  Usage: { computerId?: string } | undefined;
  Profile: undefined;
  DeleteAccount: undefined;
  Status: undefined;
  Security: undefined;
  Password: undefined;
  TwoFactor: undefined;
  /** Everywhere the account is signed in. */
  Sessions: undefined;
  /** Lets another device in. */
  ApproveSignIn: undefined;
  Computers: undefined;
  ConnectComputer: undefined;
  Appearance: undefined;
  Blocked: undefined;
  About: undefined;
  // Before anyone is signed in.
  Welcome: undefined;
  CreateAccount: undefined;
  CheckEmail: { email: string };
  SignIn: undefined;
  SecondFactor: undefined;
  ForgotPassword: { email?: string } | undefined;
  ComputerSignIn: undefined;
  Server: undefined;
  /** What a new account still needs. */
  Setup: undefined;
  /** Covers the app while nothing in it can be used. */
  Stopped: undefined;
};

export type PagesNavigation = NativeStackNavigationProp<Pages>;
