import type { IssueStateFilter } from "@misty/work/git/issue_list";
import type { WorkingDiffScope } from "@misty/work/git/repository_types";
import type { DiffSource, PullRequestFilter } from "@misty/work/git/repository_requests";
import type { StartedOnIssue } from "@misty/work/git/tracker_requests";
import type { TrackerStatus } from "@misty/work/git/tracker_references";
import type { ExternalIssueTarget, ExternalTrackerProvider } from "@misty/ui/review";
import type { NativeStackNavigationProp } from "@react-navigation/native-stack";
import type { Step } from "@/places/file_words";
import type { ReviewedPull } from "@/repository/review_store";
import type { PhoneFile } from "@/places/source";
import type { StorageService } from "../../modules/session/storage";

/** The pages pushed over the app's tabs, and what each needs. */
export type Pages = {
  /** `tab` is one to open on, such as from a notification. */
  Home: { tab?: "work" | "calendar" | "chats" | "tasks" | "library" } | undefined;
  Conversation: { id: string };
  /** How a Bot is set up and what it does. Its thread is a conversation. */
  Bot: { id: string };
  /** Left out for a new Bot. */
  BotEditor: { id: string } | undefined;
  /** One side of a Bot. */
  BotPart: { id: string; part: "sites" | "automations" | "exchanges" | "audit" };
  BotAutomation: { botId: string; id: string };
  /** A job of a Bot, with its report. */
  BotJob: { botId: string; id: string };
  /** One file a Bot's job changed. */
  BotJobFile: { botId: string; id: string; path: string };
  /** Groups of the person's own Bots. */
  BotGroups: undefined;
  BotGroup: { id: string };
  /** Private Misty Calendar week & day plan. */
  Calendar: undefined;
  /** What a conversation's agent did and used. */
  Overview: { id: string };
  /** What a conversation's helpers do beside the agent itself. */
  BackgroundTasks: { id: string };
  /** The workspaces of every computer. */
  Workspaces: undefined;
  /** `problem` is what went wrong while it was made. */
  Workspace: { id: string; problem?: string };
  /** `issue` is what the workspace is started on. */
  AddWorkspace: { computerId?: string; issue?: StartedOnIssue } | undefined;
  /** Another checkout of a workspace's repository. `branch` and `base` are what it starts with, such as for an issue. */
  NewWorktree: { workspaceId: string; branch?: string; base?: string; issue?: StartedOnIssue };
  /** A folder of a workspace, by its place in it. The workspace's own is "". */
  Folder: { workspaceId: string; path: string };
  WorkspaceFile: { workspaceId: string; path: string; line?: number };
  /** A shell in a workspace, on its computer. */
  Terminal: { workspaceId: string; /** A command to start with, in a shell of its own. */ run?: string };
  /** What a workspace's `misty.json` can run. */
  Scripts: { workspaceId: string };
  /** Looks for workspaces and worktrees on a computer that aren't needed anymore. */
  Cleanup: { computerId: string };
  /** What is changed in a workspace and not committed yet. */
  Changes: { workspaceId: string };
  /** One file's changes, in a workspace's repository or as a turn recorded them. */
  Diff: { path: string } & ({ workspaceId: string; source: DiffSource; /** Its comments and what was looked at come with it. */ pull?: ReviewedPull } | { conversationId: string; runId: string });
  Conflict: { workspaceId: string; path: string };
  Commits: { workspaceId: string };
  Commit: { workspaceId: string; sha: string };
  /** A workspace's project in the Editor, with a file to open. */
  Editor: { workspaceId: string; path?: string; line?: number };
  /** `project` is a project's address, `device:<id>:/path`, here and in the pages after it. */
  GitHistory: { project: string };
  ProjectCommit: { project: string; sha: string };
  ProjectDiff: { project: string; path: string; source: { kind: "commit"; sha: string; parent: number } | { kind: "working"; scope: WorkingDiffScope } };
  ProjectConflict: { project: string; path: string };
  GitBranches: { project: string };
  /** Replays `branch`, or the open one, onto another. */
  GitRebase: { project: string; onto?: string; branch?: string };
  GitStashes: { project: string };
  GitTags: { project: string };
  GitRemotes: { project: string };
  GitBisect: { project: string };
  GitWorktrees: { project: string };
  GitSubmodules: { project: string };
  /** What Git did that can be taken back, and commits no branch has anymore. */
  GitUndo: { project: string };
  FileHistory: { project: string; relative: string };
  /** Who last changed each line. */
  Blame: { project: string; relative: string; line?: number };
  PullRequests: { workspaceId: string };
  /** `url` is given for one that can be too old for its repository's list, here and for an issue. */
  PullRequest: { workspaceId: string; number: number; filter: PullRequestFilter; url?: string };
  /** A pull request's changes, a stop at a time. */
  GuidedReview: { workspaceId: string; pull: ReviewedPull };
  /** What a check's jobs printed, for the revision that was looked at. */
  Check: { workspaceId: string; number: number; url: string; headSha: string; name: string; checkUrl: string; open: boolean };
  /** The issues of a workspace's repository, where it is kept. */
  Issues: { workspaceId: string };
  Issue: { workspaceId: string; number: number; filter: IssueStateFilter; url?: string };
  /** The pull requests and issues of every repository on the owner's computers. */
  Inbox: undefined;
  /** Linear and Jira issues, through a computer's sign-in to them. */
  Trackers: { computerId: string; /** The issue that was just saved, to show it. */ saved?: { tracker: ExternalTrackerProvider; key: string; at: number } };
  /** Writes a Linear or Jira issue with the sign-in that was shown. */
  TrackerIssue: { computerId: string; connection: TrackerStatus; target: ExternalIssueTarget };
  NewIssue: { workspaceId: string };
  /** `messageId` is a message to bring into view. */
  Chat: { id: string; messageId?: string };
  /** The voice call this phone is in. */
  Call: undefined;
  /** Conversations that left the list. */
  Archived: undefined;
  /** The message the thread hangs from. */
  Thread: { id: string; spaceId: string; messageId?: string };
  ChatMembers: { id: string };
  ChatMessages: { id: string; kind: "pinned" | "threads" };
  /** A file that went with a message or a task. */
  Attachment: { id: string; spaceId: string; name: string; size: number };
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
  /** What a Library file is, and who changed it. */
  FileDetails: { id: string; tab?: "details" | "activity" };
  /** One of the person's own places in Files, or with a `trail` the last folder of it. */
  Place: { placeId: string; trail?: Step[]; /** Words to start searching the whole place for. */ find?: string };
  /** A file from one of those places. */
  PlacedFile: { placeId: string; file: PhoneFile; trail: Step[] };
  /** Where these files should go, or what to compare the first one with. */
  PickFolder: { placeId: string; files: PhoneFile[]; how: "copy" | "move" | "merge" | "compare" };
  /** What the person opened, starred and put together in Files, and every Trash. */
  FilesOverview: undefined;
  /** `key` is the tag's name or the album's ID. */
  FilesKept: { what: "recent" | "starred" | "tag" | "album"; key?: string };
  FilesAlbums: undefined;
  /** Where the photos of a place were taken. */
  FilesMap: { placeId: string };
  /** Without `month`, all of them. */
  FilesDates: { placeId: string; month?: string };
  FilesTransfers: undefined;
  FilesTrash: { placeId: string };
  FilesArchive: { placeId: string; file: PhoneFile };
  FilesSizes: { placeId: string; folder: PhoneFile };
  FilesDuplicates: { placeId: string; folder: PhoneFile };
  /** Two files or two folders. */
  FilesCompare: { left: { placeId: string; file: PhoneFile }; right: { placeId: string; file: PhoneFile } };
  FilesRename: { placeId: string; files: PhoneFile[] };
  /** With `into`, the folder is merged into that one. */
  FilesArrange: { placeId: string; folder: PhoneFile; into?: Step };
  FilesVersions: { placeId: string; file: PhoneFile };
  Settings: undefined;
  /** What may reach the lock screen. */
  Notifications: undefined;
  /** What the owner's agents remember. */
  Memory: undefined;
  /** Left out for a new memory file. */
  MemoryEditor: { id?: string; spaceId?: string; prefix?: string } | undefined;
  /** A computer's skills and MCP servers. */
  Extensions: { computerId?: string } | undefined;
  Extension: { computerId: string; id: string };
  ExtensionRepos: { computerId: string };
  EditorAi: undefined;
  /** The storage Files opens on this phone. */
  StorageAccounts: undefined;
  /** Without `id`, a new one. */
  StorageAccount: { service: StorageService; id?: string };
  /** What is left of the agents' plans on a computer, and what its runs used. */
  Usage: { computerId?: string } | undefined;
  /** `exporting` opens the way to copy the account out at once. */
  Profile: { exporting?: boolean } | undefined;
  DeleteAccount: undefined;
  Status: undefined;
  Security: undefined;
  DeviceTrust: undefined;
  Recovery: undefined;
  Password: undefined;
  TwoFactor: undefined;
  /** Everywhere the account is signed in. */
  Sessions: undefined;
  /** Lets another device in. */
  ApproveSignIn: undefined;
  /** Confirms a device that signed in. `name` is one that was just let in and is about to ask. */
  ConfirmDevice: { name?: string } | undefined;
  Computers: undefined;
  Computer: { id: string };
  /** What agents there may do without asking. */
  ComputerPermissions: { id: string };
  /** What other devices did there. */
  ComputerLog: { id: string };
  ConnectComputer: undefined;
  Appearance: undefined;
  Blocked: undefined;
  About: undefined;
  /** The accounts this phone is signed in to. */
  Accounts: undefined;
  /** How changes in files are shown. */
  Diffs: undefined;
  /** What Misty keeps on this phone to be quick. */
  Storage: undefined;
  /** What Misty is made with, or the words of the one `at` this place in the list. */
  Licenses: { at: number } | undefined;
  WhatsNew: undefined;
  // Before anyone is signed in.
  Welcome: undefined;
  CreateAccount: undefined;
  CheckEmail: { email: string };
  SignIn: undefined;
  SecondFactor: undefined;
  ForgotPassword: { email?: string } | undefined;
  ComputerSignIn: undefined;
  /** Waits for another device of the account to confirm this phone. */
  ConfirmPhone: undefined;
  Server: undefined;
  /** What a new account still needs. */
  Setup: undefined;
  /** Covers the app while nothing in it can be used. */
  Stopped: undefined;
};

export type PagesNavigation = NativeStackNavigationProp<Pages>;
