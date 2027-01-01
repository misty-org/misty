import { useCallback, useLayoutEffect, useRef, useState } from "react";
import {
  ExternalTracker,
  type ExternalTrackerIssue,
  type ExternalIssueActions,
  type ExternalTrackerProvider,
  type TrackerToken,
} from "@misty-ui/desktop";
import { linkedTrackerThread } from "./taskWorkspace";
import { invoke } from "@api/native/invoke";
import { addJiraSite } from "./jiraHelpers";
import { JiraSitesBar } from "./JiraSitesBar";
import { openExternalLink } from "@shared/platform/openExternalLink";
import {
  issueWorkspaceName,
  trackerLookup,
  trackerProblems,
  validJiraSite,
  type TrackerStatus,
} from "@misty/core/git/trackerReferences";
import {
  findTrackerIssues,
  isConnected,
  prepareTrackerIssue,
  readTracker,
  sameConnection,
  saveTrackerIssue,
} from "./trackerConnection";

interface Props {
  scope: string;
  personal: boolean;
  onCreate(name: string, trackerRef: string): void;
  onVisit(id: string): void;
  onClose(): void;
}
export function ExternalTrackerPanel(props: Props) {
  const [provider, setProvider] = useState<ExternalTrackerProvider>("linear");
  return (
    <ScopedTracker
      key={JSON.stringify([props.scope, provider])}
      {...props}
      provider={provider}
      onProvider={setProvider}
    />
  );
}

function ScopedTracker({
  scope,
  provider,
  onProvider,
  personal,
  onCreate,
  onVisit,
  onClose,
}: Props & {
  provider: ExternalTrackerProvider;
  onProvider(provider: ExternalTrackerProvider): void;
}) {
  const [connection, setConnection] = useState<TrackerStatus>();
  const [issues, setIssues] = useState<ExternalTrackerIssue[]>();
  const [busy, setBusy] = useState<string>();
  const [error, setError] = useState<string>();
  const generation = useRef(0);
  const active = useCallback((id: number) => generation.current === id, []);
  const start = useCallback((label: string) => {
    setError(undefined);
    setBusy(label);
    return ++generation.current;
  }, []);
  const finish = useCallback(
    (id: number, message?: string) => {
      if (!active(id)) return;
      setBusy(undefined);
      setError(message);
    },
    [active],
  );
  const read = useCallback(() => readTracker(scope, provider), [provider, scope]);
  const refresh = useCallback(async () => {
    const id = start("Checking connection");
    setIssues(undefined);
    setConnection(undefined);
    try {
      const status = await read();
      if (active(id)) setConnection(status);
      finish(id);
    } catch {
      finish(id, trackerProblems.connection);
    }
  }, [active, finish, read, start]);
  const cancel = useCallback(() => {
    generation.current += 1;
  }, []);
  useLayoutEffect(() => {
    void refresh();
    return cancel;
  }, [refresh, cancel]);
  function connect(input?: TrackerToken) {
    if (!connection || busy) return;
    if (input && provider === "jira" && !validJiraSite(input.siteUrl ?? "")) {
      setError("Enter a Jira Cloud site such as https://your-team.atlassian.net.");
      return;
    }
    const id = start(input ? "Verifying connection" : "Removing connection");
    const failure = input
      ? "Couldn’t verify the connection. Check the site, key and read permissions."
      : "Couldn’t remove the connection. Refresh and try again.";
    setIssues(undefined);
    // Keep credential fields out of state and errors. The native side verifies and stores them.
    void invoke("repo_issue_tracker_connect", {
      scope,
      request: input
        ? { provider, action: "set_token", ...input }
        : { provider, action: "disconnect", connectionId: connection.connectionId },
    }).then(
      () => {
        if (active(id)) {
          if (provider === "jira" && input?.siteUrl) {
            try {
              addJiraSite(scope, input.siteUrl);
            } catch {
              // Ignore duplicate or non-canonical site label errors.
            }
          }
          void refresh();
        }
      },
      () => finish(id, failure),
    );
  }
  async function search(input: string) {
    if (!connection || !isConnected(connection) || busy) return;
    setIssues(undefined);
    const lookup = trackerLookup(input, connection);
    if (!lookup) {
      setError(trackerProblems.lookup);
      return;
    }
    const id = start("Finding issues");
    try {
      const found = await findTrackerIssues(scope, connection, lookup);
      const loaded = found.map(({ workspace, ...issue }) => ({
        ...issue,
        linked: !!workspace || !!linkedTrackerThread(scope, issue.trackerRef),
      }));
      if (!active(id)) return;
      setIssues(loaded);
      finish(id);
    } catch {
      finish(id, trackerProblems.search);
    }
  }
  async function select(issue: ExternalTrackerIssue, action: "open" | "create") {
    if (!connection?.connectionId || busy || !issues?.includes(issue)) return;
    const id = start("Checking connection");
    try {
      const current = await read();
      if (!active(id)) return;
      if (!sameConnection(current, connection)) {
        setConnection(current);
        setIssues(undefined);
        finish(id, trackerProblems.changed);
        return;
      }
      if (action === "open") await openExternalLink(issue.url);
      else {
        const attached = linkedTrackerThread(scope, issue.trackerRef);
        if (attached) onVisit(attached);
        else onCreate(issueWorkspaceName(issue), issue.trackerRef);
      }
      finish(id);
    } catch {
      finish(id, "Couldn’t open this issue. Refresh the connection and try again.");
    }
  }
  function editorActions(): ExternalIssueActions | undefined {
    if (!connection || !isConnected(connection)) return;
    const bound = connection;
    const id = generation.current;
    const allowed = (target: { key: string; id?: string; kind: string }) => {
      if (!active(id) || busy) throw Error("Tracker changed");
      if (
        target.kind === "edit" &&
        !issues?.some((i) => i.key === target.key && i.id === target.id)
      )
        throw Error("Issue changed");
    };
    return {
      async prepare(target) {
        allowed(target);
        const snapshot = await prepareTrackerIssue(scope, bound, target);
        allowed(target);
        return snapshot;
      },
      async save(change) {
        allowed(change.target);
        return saveTrackerIssue(scope, bound, change, () => allowed(change.target));
      },
    };
  }
  return (
    <div className="flex min-h-0 flex-1 flex-col">
      {provider === "jira" && <JiraSitesBar scope={scope} connectedSite={connection?.siteUrl} />}
      <ExternalTracker
        editor={editorActions()}
        provider={provider}
        personal={personal}
        onProvider={onProvider}
        ready={!!connection}
        busy={busy}
        error={error}
        issues={issues}
        account={connection?.connected ? connection.accountName || "Connected" : undefined}
        site={connection?.siteUrl ?? undefined}
        onConnect={connect}
        onDisconnect={() => connect()}
        onRefresh={refresh}
        onSearch={search}
        onCreate={(issue) => select(issue, "create")}
        onOpen={(issue) => select(issue, "open")}
        onClose={onClose}
      />
    </div>
  );
}
