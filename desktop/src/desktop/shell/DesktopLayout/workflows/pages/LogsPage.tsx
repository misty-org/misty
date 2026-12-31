import { lazy, useCallback, useEffect, useMemo, useState } from "react";
import { Download, Play, RefreshCw, ScrollText, Workflow as WorkflowIcon } from "lucide-react";
import {
  Badge,
  ChoiceGroup,
  CollectionFilterMenu,
  EmptyState,
  IconButton,
  MenuItem,
  ToolSuspense,
} from "@misty-ui/desktop";
import type { RunStatus, RunTrigger } from "@misty/workflows";
import {
  atText,
  runState,
  statusWords,
  tookText,
  triggerWords,
} from "@/desktop/shell/DesktopLayout/workflows/runWords";
import { restoreDraft, runNow } from "@/desktop/shell/DesktopLayout/workflows/workflowActions";
import { download } from "@/desktop/shell/DesktopLayout/workflows/workflowFiles";
import {
  askHost,
  attempt,
  onWorkflowEvent,
  type Run,
  type RunDetails,
} from "@/desktop/shell/DesktopLayout/workflows/workflowHost";
import { editorForRun } from "@/desktop/shell/DesktopLayout/workflows/workflowEditor";
import { useList } from "@/desktop/shell/DesktopLayout/workflows/workflowLists";
import { openChat, openPlace } from "@/desktop/shell/DesktopLayout/workflows/workflowPaths";
import { writeCsv } from "./csv";
import { Listing, Name, Quiet } from "./Listing";
import { RunDetailsPane } from "./RunDetailsPane";
import { RunsDashboard } from "./RunsDashboard";

const RunSnapshot = lazy(() => import("./RunSnapshot"));

const any = "any";
const day = 86_400_000;
const spans = [
  { value: "1", label: "Last day" },
  { value: "7", label: "Last 7 days" },
  { value: "30", label: "Last 30 days" },
  { value: any, label: "Any time" },
];

const lengths = [
  { value: any, label: "Any length" },
  { value: "10", label: "Over 10 seconds" },
  { value: "60", label: "Over a minute" },
  { value: "600", label: "Over 10 minutes" },
  { value: "3600", label: "Over an hour" },
];

const lengthOf = ({ startedAt, endedAt }: Run) => (endedAt ?? Date.now()) - startedAt;

/** Whatever ran, newest first. `at` is a run, or `workflow:` and the workflow whose runs to show. */
export function LogsPage({ at }: { at: string }) {
  const overview = useList("overview").items;
  const workflows = overview?.workflows ?? [];
  const folders = overview?.folders ?? [];
  const [view, setView] = useState<"logs" | "dashboard">("logs");
  const [workflow, setWorkflow] = useState(any);
  const [status, setStatus] = useState(any);
  const [trigger, setTrigger] = useState(any);
  const [span, setSpan] = useState(any);
  const [folder, setFolder] = useState(any);
  const [length, setLength] = useState(any);
  const [past, setPast] = useState<RunDetails | null>(null);
  const [search, setSearch] = useState("");
  const [runs, setRuns] = useState<Run[]>();
  const [problem, setProblem] = useState("");
  const [open, setOpen] = useState("");

  useEffect(() => {
    const own = at.startsWith("workflow:") ? at.slice(9) : "";
    setWorkflow(own || any);
    setOpen(own ? "" : at);
  }, [at]);

  const read = useCallback(async () => {
    try {
      const found = await askHost<Run[]>("runs", {
        workflow: workflow === any ? undefined : workflow,
        status: status === any ? undefined : status,
        trigger: trigger === any ? undefined : trigger,
        after:
          view === "dashboard"
            ? Date.now() - (span === any ? 30 : Number(span)) * day
            : span === any
              ? undefined
              : Date.now() - Number(span) * day,
        search,
        limit: view === "dashboard" ? 1000 : 200,
      });
      setRuns(found);
      setProblem("");
    } catch (error) {
      setProblem(error instanceof Error ? error.message : String(error));
    }
  }, [workflow, status, trigger, span, search, view]);

  useEffect(() => {
    let timer: ReturnType<typeof setTimeout> | undefined = setTimeout(() => {
      timer = undefined;
      void read();
    }, 120);
    const stop = onWorkflowEvent((event) => {
      if (event.kind !== "run" || timer) return;
      timer = setTimeout(() => {
        timer = undefined;
        void read();
      }, 500);
    });
    return () => {
      stop();
      clearTimeout(timer);
    };
  }, [read]);

  const save = () =>
    void attempt(async () => {
      const rows = (shown ?? []).map((run) => [
        run.workflowName,
        new Date(run.startedAt).toISOString(),
        statusWords[run.status],
        triggerWords[run.trigger],
        run.endedAt ? run.endedAt - run.startedAt : "",
        run.error ?? "",
      ]);
      const head = ["Workflow", "Date", "Status", "Trigger", "Duration in ms", "Error"];
      download("workflow-logs.csv", writeCsv([head, ...rows]), "text/csv");
    });

  const canvas = useMemo(
    () => (past?.snapshot ? editorForRun({ ...past, snapshot: past.snapshot }) : null),
    [past],
  );
  const show = (id: string) => {
    setOpen(id);
    setPast(null);
  };
  const inFolder = new Set(
    workflows.filter((each) => each.folderId === folder).map(({ id }) => id),
  );
  const shown = runs?.filter(
    (run) =>
      (folder === any || inFolder.has(run.workflowId)) &&
      (length === any || lengthOf(run) >= Number(length) * 1000),
  );

  const pick = (label: string, value: string, onChange: (value: string) => void) => ({
    label,
    submenu: true,
    value,
    defaultValue: any,
    onChange,
  });
  const filtered = [workflow, status, trigger, span, folder, length].some((each) => each !== any);
  return (
    <Listing
      title="Logs"
      items={shown}
      problem={problem}
      reload={() => void read()}
      search={search}
      onSearch={setSearch}
      selected={open}
      onOpen={(run) => show(run.id)}
      menu={(run) => (
        <>
          {run.chats.map((chat, index) => (
            <MenuItem
              key={chat}
              label={run.chats.length > 1 ? `Open chat ${index + 1}` : "Open chat"}
              onSelect={() => openChat(chat)}
            />
          ))}
          {workflows.find(({ id }) => id === run.workflowId)?.live ? (
            <MenuItem icon={Play} label="Run now" onSelect={() => void runNow(run.workflowId)} />
          ) : null}
          <MenuItem
            icon={WorkflowIcon}
            label="Open workflow"
            onSelect={() => openPlace({ view: "workflow", id: run.workflowId })}
          />
        </>
      )}
      body={
        canvas && past ? (
          <ToolSuspense label="Opening the workflow" what="the workflow">
            <RunSnapshot
              key={past.id}
              editor={canvas}
              onBack={() => setPast(null)}
              onRestore={
                workflows.some(({ id }) => id === past.workflowId)
                  ? () => void restoreDraft(past.workflowId, past.snapshot!)
                  : undefined
              }
            />
          </ToolSuspense>
        ) : view === "dashboard" && shown ? (
          <RunsDashboard
            runs={shown}
            days={span === any ? 30 : Number(span)}
            onWorkflow={(id) => {
              setWorkflow(id);
              setView("logs");
            }}
          />
        ) : undefined
      }
      columns={[
        {
          title: "Workflow",
          show: ({ workflowName }) => <Name>{workflowName}</Name>,
          sort: ({ workflowName }) => workflowName,
        },
        {
          title: "Date",
          show: ({ startedAt }) => <Quiet>{atText(startedAt)}</Quiet>,
          sort: ({ startedAt }) => startedAt,
        },
        {
          title: "Status",
          show: (run) => <Badge tone={runState(run).tone}>{runState(run).words}</Badge>,
          sort: (run) => runState(run).words,
        },
        {
          title: "Trigger",
          show: (run) => <Quiet>{run.event ?? triggerWords[run.trigger]}</Quiet>,
          sort: (run) => run.event ?? triggerWords[run.trigger],
        },
        {
          title: "Duration",
          show: ({ startedAt, endedAt }) => <Quiet>{tookText(startedAt, endedAt)}</Quiet>,
          sort: lengthOf,
        },
      ]}
      actions={
        <>
          <ChoiceGroup
            label="View"
            size="sm"
            track="well"
            value={view}
            options={[
              { value: "logs", label: "Logs" },
              { value: "dashboard", label: "Dashboard" },
            ]}
            onChange={setView}
          />
          <CollectionFilterMenu
            label="Filter logs"
            active={filtered}
            onReset={() => {
              setWorkflow(any);
              setStatus(any);
              setTrigger(any);
              setSpan(any);
              setFolder(any);
              setLength(any);
            }}
            groups={[
              {
                ...pick("Workflow", workflow, setWorkflow),
                options: [
                  { value: any, label: "Every workflow" },
                  ...workflows.map(({ id, name }) => ({ value: id, label: name })),
                ],
              },
              {
                ...pick("Status", status, setStatus),
                options: [
                  { value: any, label: "Any status" },
                  ...(Object.keys(statusWords) as RunStatus[]).map((value) => ({
                    value,
                    label: statusWords[value],
                  })),
                ],
              },
              {
                ...pick("Trigger", trigger, setTrigger),
                options: [
                  { value: any, label: "Any trigger" },
                  ...(Object.keys(triggerWords) as RunTrigger[]).map((value) => ({
                    value,
                    label: triggerWords[value],
                  })),
                ],
              },
              { ...pick("When", span, setSpan), options: spans },
              { ...pick("Duration", length, setLength), options: lengths },
              ...(folders.length
                ? [
                    {
                      ...pick("Folder", folder, setFolder),
                      options: [
                        { value: any, label: "Every folder" },
                        ...folders.map(({ id, name }) => ({ value: id, label: name })),
                      ],
                    },
                  ]
                : []),
            ]}
          />
          <IconButton label="Export CSV" disabled={!runs?.length} onClick={save}>
            <Download />
          </IconButton>
          <IconButton label="Refresh" onClick={() => void read()}>
            <RefreshCw />
          </IconButton>
        </>
      }
      empty={
        <EmptyState
          icon={ScrollText}
          title={filtered ? "Nothing matches" : "Nothing has run yet"}
        />
      }
      end={
        open
          ? {
              id: "run",
              label: "Run",
              width: 420,
              minWidth: 320,
              onClose: () => {
                show("");
                if (at === open) openPlace({ view: "logs" });
              },
              content: <RunDetailsPane key={open} id={open} canvas={canvas} onCanvas={setPast} />,
            }
          : undefined
      }
    />
  );
}
