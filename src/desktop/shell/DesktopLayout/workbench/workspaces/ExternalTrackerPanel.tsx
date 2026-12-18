import { useCallback, useLayoutEffect, useRef, useState } from "react";
import {
  ExternalTracker,
  type ExternalTrackerIssue,
  type ExternalIssueActions,
  type ExternalIssueSnapshot,
  type ExternalTrackerProvider,
  type TrackerToken,
} from "@misty/ui";
import { digest } from "./workspace_recovery";
import { linkedTrackerWorkspace } from "./catalog";
import { invoke } from "@/native/invoke";
import { OAuthBrokerConnect } from "@/features/plugins/OAuthBrokerConnect";
import { addJiraSite, validateRequiredJiraFields } from "./jira_helpers";
import { JiraSitesBar } from "./JiraSitesBar";
import { openExternalLink } from "@/shared/platform/open_external_link";
import {
  trackerLookup,
  trackedIssues,
  validJiraSite,
  type TrackerStatus,
} from "./tracker_references";

interface Props {
  scope: string;
  personal: boolean;
  onCreate(name: string, trackerRef: string): void;
  onVisit(id: string): void;
  onClose(): void;
}
function validWorkflow(snapshot: ExternalIssueSnapshot, editing: boolean) {
  const flow = snapshot.workflow;
  if (flow == null) return true; // Older hosts still support ordinary text edits.
  const name = (v: string) => typeof v === "string" && !!v.trim() && v.length <= 512;
  const id = (v: string) => typeof v === "string" && /^[A-Za-z0-9-]{1,128}$/.test(v);
  return (
    editing &&
    id(flow.id) &&
    name(flow.name) &&
    Array.isArray(flow.options) &&
    flow.options.length <= 400 &&
    flow.options.every(
      (row) =>
        row && id(row.id) && id(row.toId) && row.toId !== flow.id && name(row.name) && name(row.to),
    ) &&
    new Set(flow.options.map((row) => row.id)).size === flow.options.length
  );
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
  const read = useCallback(async () => {
    const statuses = await invoke<TrackerStatus[]>("repo_issue_tracker_status", { scope });
    const status = statuses.find((row) => row.provider === provider);
    if (!status || (status.connected && (!status.connectionId || !status.siteUrl)))
      throw new Error();
    return status;
  }, [provider, scope]);
  const refresh = useCallback(async () => {
    const id = start("Checking connection");
    setIssues(undefined);
    setConnection(undefined);
    try {
      const status = await read();
      if (active(id)) setConnection(status);
      finish(id);
    } catch {
      finish(id, "Couldn’t read the connection. Check your account and try again.");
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
    if (!connection?.connectionId || busy) return;
    setIssues(undefined);
    const lookup = trackerLookup(input, connection);
    if (!lookup) {
      setError("Use an issue key, a title or a link from this tracker.");
      return;
    }
    const id = start("Finding issues");
    try {
      const rows = await invoke<
        (Omit<ExternalTrackerIssue, "trackerRef" | "linked"> & {
          provider: ExternalTrackerProvider;
          id: string;
        })[]
      >("repo_issue_tracker_search", {
        scope,
        provider,
        connectionId: connection.connectionId,
        query: lookup.query,
        limit: 50,
      });
      if (!active(id)) return;
      const loaded = await Promise.all(
        trackedIssues(rows, connection, lookup.match).map(async ({ id: issueId, ...entry }) => {
          const trackerRef = await digest(JSON.stringify([scope, provider, issueId, entry.url]));
          return {
            ...entry,
            id: issueId,
            trackerRef,
            linked: !!linkedTrackerWorkspace(scope, trackerRef),
          };
        }),
      );
      if (!active(id)) return;
      setIssues(loaded);
      finish(id);
    } catch {
      finish(id, "Couldn’t find issues. Check your connection or try a different search.");
    }
  }
  async function select(issue: ExternalTrackerIssue, action: "open" | "create") {
    if (!connection?.connectionId || busy || !issues?.includes(issue)) return;
    const id = start("Checking connection");
    try {
      const current = await read();
      if (!active(id)) return;
      if (
        !current.connected ||
        current.connectionId !== connection.connectionId ||
        current.siteUrl !== connection.siteUrl
      ) {
        setConnection(current);
        setIssues(undefined);
        finish(id, "The tracker connection changed. Check your account and search again.");
        return;
      }
      if (action === "open") await openExternalLink(issue.url);
      else {
        const attached = linkedTrackerWorkspace(scope, issue.trackerRef);
        if (attached) onVisit(attached);
        else
          onCreate(
            (issue.key + " " + issue.title.replace(/\s+/g, " ")).slice(0, 80).trim(),
            issue.trackerRef,
          );
      }
      finish(id);
    } catch {
      finish(id, "Couldn’t open this issue. Refresh the connection and try again.");
    }
  }
  function editorActions(): ExternalIssueActions | undefined {
    if (!connection?.connected || !connection.connectionId) return;
    const bound = connection;
    const args = { scope, provider, connectionId: bound.connectionId };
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
        const snapshot = await invoke<ExternalIssueSnapshot>("repo_issue_tracker_prepare", {
          ...args,
          target,
        });
        allowed(target);
        if (
          !snapshot.ticket ||
          !snapshot.revision ||
          !snapshot.viewer ||
          !snapshot.project ||
          !validWorkflow(snapshot, target.kind === "edit") ||
          !Array.isArray(snapshot.types) ||
          typeof snapshot.title !== "string" ||
          !(snapshot.description === null || typeof snapshot.description === "string") ||
          (provider === "linear"
            ? !Number.isInteger(snapshot.priority) || snapshot.types.length !== 0
            : snapshot.priority !== null || (target.kind === "create" && !snapshot.types.length))
        )
          throw Error("Invalid issue");
        return snapshot;
      },
      async save(change) {
        allowed(change.target);
        if (provider === "jira" && change.target.kind === "create") {
          const check = validateRequiredJiraFields(
            [{ key: "title", name: "Summary", required: true, type: "string" }],
            { title: change.title },
          );
          if (!check.valid) {
            throw Error(check.missing.map((item) => item.message).join(" "));
          }
        }
        const latest = await read();
        allowed(change.target);
        if (
          !latest.connected ||
          latest.connectionId !== bound.connectionId ||
          latest.siteUrl !== bound.siteUrl
        )
          throw Error("The tracker connection changed.");
        const key = await invoke<string>("repo_issue_tracker_apply", { ...args, change });
        allowed(change.target);
        const expected = change.target;
        if (
          typeof key !== "string" ||
          !trackerLookup(key, bound)?.match ||
          (expected.kind === "edit" ? expected.key !== key : !key.startsWith(expected.key + "-"))
        )
          throw Error("Invalid issue");
        return key;
      },
    };
  }
  return (
    <div className="flex min-h-0 flex-1 flex-col">
      {connection && !connection.connected && (
        <OAuthBrokerConnect
          provider={provider}
          compact
          deferLoad
          onConnected={() => void refresh()}
        />
      )}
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
