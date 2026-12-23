import type { DiffSource, PullRequestFilter } from "@misty/work/git/repository_requests";
import type { NativeStackNavigationProp } from "@react-navigation/native-stack";
import type { Step } from "@/places/file_words";
import type { PhoneFile } from "@/places/source";

/** The pages pushed over the app's tabs, and what each needs. */
export type Pages = {
  Home: undefined;
  Conversation: { id: string };
  /** What a conversation's agent did and used. */
  Overview: { id: string };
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
  /** `messageId` is a message to bring into view. */
  Chat: { id: string; messageId?: string };
  /** The message the thread hangs from. */
  Thread: { id: string; messageId?: string };
  ChatMembers: { id: string };
  ChatMessages: { id: string; kind: "pinned" | "threads" };
  Task: { id: string };
  /** `version` is an older one to look at. */
  File: { id: string; version?: number };
  /** One of the person's own places in Files, or with a `trail` the last folder of it. */
  Place: { placeId: string; trail?: Step[]; /** Words to start searching the whole place for. */ find?: string };
  /** A file from one of those places. */
  PlacedFile: { placeId: string; file: PhoneFile; trail: Step[] };
  /** Where these files should go. */
  PickFolder: { placeId: string; files: PhoneFile[]; how: "copy" | "move" };
  Settings: undefined;
  Devices: undefined;
};

export type PagesNavigation = NativeStackNavigationProp<Pages>;
