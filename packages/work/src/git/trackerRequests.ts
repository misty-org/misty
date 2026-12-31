import type {
  ExternalIssueChange,
  ExternalIssueSnapshot,
  ExternalIssueTarget,
  ExternalTrackerIssue,
  ExternalTrackerProvider,
} from "@misty-ui/shared/review";
import type { TrackerStatus } from "./trackerReferences";

/** An issue a tracker found, with the workspace that was started on it. */
export type FoundIssue = Omit<ExternalTrackerIssue, "linked" | "id"> & {
  id: string;
  workspace?: string;
};

type In<Args = object> = { tracker: ExternalTrackerProvider } & Args;
type Connected<Args = object> = In<{ connectionId: string } & Args>;

/**
 * What another device can ask about Linear and Jira. They go by the same names as a repository's own issues, and
 * `tracker` tells them apart. The sign-in to either stays on the computer.
 */
export interface TrackerRequests {
  /** Without a search, only who is signed in there. */
  "issues.list": {
    args: In<{ search?: { connectionId: string; query: string } }>;
    answer: In<{ status?: TrackerStatus; issues?: FoundIssue[] }>;
  };
  /** An issue as it is now, or what a new one needs. */
  "issues.get": {
    args: Connected<{ target: ExternalIssueTarget }>;
    answer: In<{ snapshot: ExternalIssueSnapshot }>;
  };
  "issues.create": {
    args: Connected<{ change: ExternalIssueChange }>;
    answer: In<{ key: string }>;
  };
  "items.update": { args: Connected<{ change: ExternalIssueChange }>; answer: In<{ key: string }> };
}

/** A workspace that is started on an issue: what it is called, and which issue it is. */
export interface StartedOnIssue {
  name: string;
  trackerRef: string;
}
