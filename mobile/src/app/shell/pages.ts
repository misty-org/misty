import type { RulePage } from "@misty/live/permissions/pageRules";
import type { IssueStateFilter } from "@misty/core/git/issueList";
import type { ProofPicture } from "@misty/agent-kit/build/proof";
import type { DiffSource, PullRequestFilter } from "@misty/core/git/repositoryRequests";
import type { StartedOnIssue } from "@misty/core/git/trackerRequests";
import type { TrackerStatus } from "@misty/core/git/trackerReferences";
import type { ExternalIssueTarget, ExternalTrackerProvider } from "@misty-ui/shared/review";
import type { NativeStackNavigationProp } from "@react-navigation/native-stack";
import type { ReviewedPull } from "@/features/build/repository/reviewStore";

/** The pages pushed over the app's tabs, and what each needs. */
export type Pages = {
  /** The five tabs. */
  Home: undefined;
  Conversation: { id: string };
  /** How a Bot is set up and what it does. */
  Bot: { id: string };
  NewBot: undefined;
  /** Everything one Bot was talked to about. Each is a conversation. */
  /** One side of a Bot. */
  BotPart: { id: string; part: "sites" | "exchanges" | "audit" };
  /** A job of a Bot, with its report. */
  BotJob: { botId: string; id: string };
  /** One file a Bot's job changed. */
  BotJobFile: { botId: string; id: string; path: string };
  /** Groups of the person's own Bots. */
  BotGroups: undefined;
  BotGroup: { id: string };
  /** What a conversation's agent did and used. */
  Overview: { id: string };
  /** What a conversation's helpers do beside the agent itself. */
  BackgroundTasks: { id: string };
  /** What shows that a chat's work is right. */
  ChatProof: { conversationId: string };
  ProofCheck: { conversationId: string; checkId: string };
  ProofPicture: { conversationId: string; picture: ProofPicture };
  /** The pull request a chat works on. */
  ChatPull: { conversationId: string };
  /** What a chat waits for, repeats and works towards by itself. */
  ByItself: { conversationId: string };
  /** The small computer a chat has for itself. */
  ChatMachine: { conversationId: string };
  /** What starts chats by itself on a computer, and what waits for the person there. */
  Triggers: { computerId?: string } | undefined;
  NewTrigger: { computerId: string };
  /** `why` is what a new one still needs before it can be turned on. */
  Trigger: { computerId: string; workflowId: string; why?: string };
  /** A question a workflow's run waits with. */
  RunQuestion: { computerId: string; run: string; key: string };
  /** An answer to Slack or Linear that waits for the person. */
  ReplyDraft: { computerId: string; id: string };
  /** Chats on a computer that share one job. */
  Swarms: { computerId?: string } | undefined;
  Swarm: { computerId: string; swarmId: string };
  /** One chat of a swarm. The one that plans is `coordinator`. */
  SwarmPart: { computerId: string; swarmId: string; part: string };
  /** Live computer floors, agent message pairs, and replay timeline. */
  AgentActivityMap: undefined;
  /** A workspace several people of a Space work in. */
  SharedWorkspace: { spaceId: string; id: string };
  /** Without `id`, a new chat. */
  SharedChat: { spaceId: string; workspaceId: string; id?: string };
  /** A Build chat shared view-only with this user. */
  SharedBuildChat: { sessionId: string };
  /** The open Space's workspaces, on every computer. */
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
  Terminal: {
    workspaceId: string;
    /** A command to start with, in a shell of its own. */ run?: string;
  };
  /** What a workspace's `misty.json` can run. */
  Scripts: { workspaceId: string };
  /** Looks for workspaces and worktrees on a computer that aren't needed anymore. */
  Cleanup: { computerId: string };
  /** What is changed in a workspace and not committed yet. */
  Changes: { workspaceId: string };
  /** One file's changes, in a workspace's repository or as a turn recorded them. */
  Diff: { path: string } & (
    | {
        workspaceId: string;
        source: DiffSource;
        /** Its comments and what was looked at come with it. */ pull?: ReviewedPull;
      }
    | { conversationId: string; runId: string }
  );
  Conflict: { workspaceId: string; path: string };
  Commits: { workspaceId: string };
  Commit: { workspaceId: string; sha: string };
  PullRequests: { workspaceId: string };
  /** `url` is given for one that can be too old for its repository's list, here and for an issue. */
  PullRequest: { workspaceId: string; number: number; filter: PullRequestFilter; url?: string };
  /** A pull request's changes, a stop at a time. */
  GuidedReview: { workspaceId: string; pull: ReviewedPull };
  /** What a check's jobs printed, for the revision that was looked at. */
  Check: {
    workspaceId: string;
    number: number;
    url: string;
    headSha: string;
    name: string;
    checkUrl: string;
    open: boolean;
  };
  /** The issues of a workspace's repository, where it is kept. */
  Issues: { workspaceId: string };
  Issue: { workspaceId: string; number: number; filter: IssueStateFilter; url?: string };
  /** The pull requests and issues of the open Space's repositories. */
  Inbox: undefined;
  /** Linear and Jira issues, through a computer's sign-in to them. */
  Trackers: {
    computerId: string;
    /** The issue that was just saved, to show it. */ saved?: {
      tracker: ExternalTrackerProvider;
      key: string;
      at: number;
    };
  };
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
  /** The open Space's tasks, and its Library. */
  Tasks: undefined;
  Library: undefined;
  /** Its Space is needed for a task that isn't on a list this phone read. */
  Task: { id: string; spaceId: string };
  /** The open Space's teams, with the ones put away. */
  Teams: undefined;
  NewTeam: undefined;
  /** How a team is set up. */
  Team: { id: string };
  TeamPeople: { id: string };
  TeamWorkflow: { id: string };
  /** Without `fieldId`, a new one. */
  TeamField: { id: string; fieldId?: string };
  TeamTemplate: { id: string; templateId?: string };
  /** A Space's labels. */
  Labels: { spaceId: string };
  /** `version` is an older one to look at. */
  File: { id: string; version?: number };
  /** What a Library file is, and who changed it. */
  FileDetails: { id: string; tab?: "details" | "activity" };
  /** The person's own, with the tasks that are due in every Space. */
  Calendar: undefined;
  /** What the person's agents run on and with. */
  Hub: undefined;
  /** Which agents each computer has. */
  HubAgents: undefined;
  /** How the owner's own server is doing. */
  ServerStatus: undefined;
  /** What agents may do on a page. */
  AgentRules: { page: RulePage };
  Settings: undefined;
  /** What may reach the lock screen. */
  Notifications: undefined;
  /** A computer's skills and MCP servers. */
  Extensions: { computerId?: string } | undefined;
  Extension: { computerId: string; id: string };
  ExtensionRepos: { computerId: string };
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
  SignIn: undefined;
  SecondFactor: undefined;
  ForgotPassword: { email?: string } | undefined;
  /** `scan` opens the camera at once. */
  ComputerSignIn: { scan?: boolean } | undefined;
  /** Connects this phone to the person's computers, by having one of them confirm it. */
  ConfirmPhone: undefined;
  Server: undefined;
  /** What a new account still needs. */
  Setup: undefined;
  /** Makes or joins a Space, for someone who is in none. */
  FirstSpace: undefined;
  /** Covers the app while nothing in it can be used. */
  Stopped: undefined;
};

export type PagesNavigation = NativeStackNavigationProp<Pages>;
