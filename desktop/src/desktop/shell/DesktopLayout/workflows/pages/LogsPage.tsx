import { useCallback, useEffect, useState } from "react";
import { Download, RefreshCw, ScrollText } from "lucide-react";
import { Badge, ChoiceGroup, CollectionFilterMenu, EmptyState, IconButton } from "@misty/ui";
import type { RunStatus, RunTrigger } from "@misty/workflows";
import { atText, statusTones, statusWords, tookText, triggerWords } from "../run_words";
import { download } from "../workflow_files";
import { askHost, attempt, onWorkflowEvent, type Run } from "../workflow_host";
import { useList } from "../workflow_lists";
import { openPlace } from "../workflow_paths";
import { writeCsv } from "./csv";
import { Listing, Name, Quiet } from "./Listing";
import { RunDetailsPane } from "./RunDetailsPane";
import { RunsDashboard } from "./RunsDashboard";

const any = "any";
const day = 86_400_000;
const spans = [
  { value: "1", label: "Last day" },
  { value: "7", label: "Last 7 days" },
  { value: "30", label: "Last 30 days" },
  { value: any, label: "Any time" },
];

/** Whatever ran, newest first. `at` is a run, or `workflow:` and the workflow whose runs to show. */
export function LogsPage({ at }: { at: string }) {
  const workflows = useList("overview").items?.workflows ?? [];
  const [view, setView] = useState<"logs" | "dashboard">("logs");
  const [workflow, setWorkflow] = useState(any);
  const [status, setStatus] = useState(any);
  const [trigger, setTrigger] = useState(any);
  const [span, setSpan] = useState(any);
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
      const rows = (runs ?? []).map((run) => [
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

  const pick = (label: string, value: string, onChange: (value: string) => void) => ({
    label,
    submenu: true,
    value,
    defaultValue: any,
    onChange,
  });
  const filtered = [workflow, status, trigger, span].some((each) => each !== any);
  return (
    <Listing
      title="Logs"
      items={runs}
      problem={problem}
      reload={() => void read()}
      search={search}
      onSearch={setSearch}
      selected={open}
      onOpen={(run) => setOpen(run.id)}
      body={
        view === "dashboard" && runs ? (
          <RunsDashboard
            runs={runs}
            days={span === any ? 30 : Number(span)}
            onWorkflow={(id) => {
              setWorkflow(id);
              setView("logs");
            }}
          />
        ) : undefined
      }
      columns={[
        { title: "Workflow", show: ({ workflowName }) => <Name>{workflowName}</Name> },
        { title: "Date", show: ({ startedAt }) => <Quiet>{atText(startedAt)}</Quiet> },
        {
          title: "Status",
          show: ({ status: now }) => <Badge tone={statusTones[now]}>{statusWords[now]}</Badge>,
        },
        { title: "Trigger", show: (run) => <Quiet>{triggerWords[run.trigger]}</Quiet> },
        {
          title: "Duration",
          show: ({ startedAt, endedAt }) => <Quiet>{tookText(startedAt, endedAt)}</Quiet>,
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
                setOpen("");
                if (at === open) openPlace({ view: "logs" });
              },
              content: <RunDetailsPane key={open} id={open} />,
            }
          : undefined
      }
    />
  );
}
