// Using Misty request IDs and per-window samples. No trace files or raw logs.
import { useState, useSyncExternalStore } from "react";
import { ListFilter, Trash2 } from "lucide-react";
import {
  Button,
  CopyButton,
  IconButton,
  OptionSelect,
  SearchField,
  Surface,
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
  Text,
  notify,
} from "@misty-ui/desktop";
import {
  clearRequestTraces,
  requestTraceLimit,
  requestTraceSnapshot,
  subscribeToRequestTraces,
  type RequestTrace,
} from "@/api/client/requestTraces";
import { DesktopSettingsSection as Section } from "@/features/settings";
import { describeOutcome, failure, traceDiagnostics } from "./traceDiagnostics";

const views = [
  { value: "recent", label: "Recent requests" },
  { value: "failures", label: "Latest failures" },
  { value: "common", label: "Most common failures" },
  { value: "slow", label: "Slowest spans" },
  { value: "top", label: "Top span names" },
];
function duration(ms: number) {
  return ms < 1_000 ? ms + " ms" : (ms / 1_000).toFixed(2) + " s";
}
type Summary = ReturnType<typeof traceDiagnostics>;
type Group = Summary["topSpansByCount"][number] | Summary["commonFailures"][number];

function RowGroups({
  rows,
  onInspect,
  top,
}: {
  rows: Group[];
  onInspect: (name: string) => void;
  top: boolean;
}) {
  return (
    <Table aria-label={top ? "Top span names" : "Most common failures"}>
      <TableHeader>
        <TableRow>
          <TableHead>Span</TableHead>
          <TableHead>Count</TableHead>
          {top ? (
            <>
              <TableHead>Failures</TableHead>
              <TableHead>Average</TableHead>
              <TableHead>Peak</TableHead>
            </>
          ) : (
            <>
              <TableHead>Cause</TableHead>
              <TableHead>Last seen</TableHead>
            </>
          )}
          <TableHead>Inspect</TableHead>
        </TableRow>
      </TableHeader>
      <TableBody>
        {rows.map((group) => (
          <TableRow key={group.latest.traceId}>
            <TableCell>{group.latest.name}</TableCell>
            <TableCell>{group.count}</TableCell>
            {"failureCount" in group ? (
              <>
                <TableCell>{group.failureCount}</TableCell>
                <TableCell>{duration(Math.round(group.totalDurationMs / group.count))}</TableCell>
                <TableCell>{duration(group.maxDurationMs)}</TableCell>
              </>
            ) : (
              <>
                <TableCell>{describeOutcome(group.latest)}</TableCell>
                <TableCell>{new Date(group.latest.endedAt).toLocaleTimeString()}</TableCell>
              </>
            )}
            <TableCell>
              <IconButton
                label={"Inspect " + group.latest.name}
                onClick={() => onInspect(group.latest.name)}
              >
                <ListFilter />
              </IconButton>
            </TableCell>
          </TableRow>
        ))}
      </TableBody>
    </Table>
  );
}

async function copyTraceId(row: RequestTrace) {
  if (!requestTraceSnapshot().includes(row)) {
    notify({ tone: "error", message: "This request is no longer available." });
    throw new Error("Expired trace");
  }
  try {
    await navigator.clipboard.writeText(row.traceId);
  } catch {
    notify({ tone: "error", message: "Couldn’t copy the trace ID." });
    throw new Error("Clipboard unavailable");
  }
}

function TraceTable({ rows }: { rows: readonly RequestTrace[] }) {
  return (
    <Table aria-label="Request details">
      <TableHeader>
        <TableRow>
          <TableHead>Span</TableHead>
          <TableHead>Result</TableHead>
          <TableHead>Duration</TableHead>
          <TableHead>Ended</TableHead>
          <TableHead>Trace ID</TableHead>
        </TableRow>
      </TableHeader>
      <TableBody>
        {rows.map((row) => (
          <TableRow key={row.traceId}>
            <TableCell>{row.name}</TableCell>
            <TableCell>
              <Text tone={failure(row) ? "danger" : "default"}>{describeOutcome(row)}</Text>
            </TableCell>
            <TableCell className="whitespace-nowrap tabular-nums">
              {duration(row.durationMs)}
            </TableCell>
            <TableCell className="whitespace-nowrap tabular-nums">
              {new Date(row.endedAt).toLocaleTimeString()}
            </TableCell>
            <TableCell>
              <div className="flex min-w-0 items-center gap-1">
                <Text className="w-36 select-text" size="meta">
                  {row.traceId}
                </Text>
                <CopyButton label="Copy trace ID" onCopy={() => copyTraceId(row)} />
              </div>
            </TableCell>
          </TableRow>
        ))}
      </TableBody>
    </Table>
  );
}

export function RequestTraces({ embedded = false }: { embedded?: boolean } = {}) {
  const rows = useSyncExternalStore(subscribeToRequestTraces, requestTraceSnapshot);
  const [view, setView] = useState("recent");
  const [query, setQuery] = useState("");
  const [limit, setLimit] = useState(20);
  const search = query.trim().toLowerCase();
  const filtered = search
    ? rows.filter((row) =>
        [row.traceId, row.name, describeOutcome(row)].some((value) =>
          value.toLowerCase().includes(search),
        ),
      )
    : rows;
  const summary = traceDiagnostics(filtered);
  const groups =
    view === "common" ? summary.commonFailures : view === "top" ? summary.topSpansByCount : null;
  const visible =
    view === "failures"
      ? summary.latestFailures
      : view === "slow"
        ? summary.slowestSpans
        : filtered.slice(0, limit);
  function filter(value: string) {
    setQuery(value);
    setLimit(20);
  }
  const content = (
    <div className="@container/traces flex min-w-0 flex-col gap-3 py-2">
      <div className="grid min-w-0 items-center gap-2 @md/traces:grid-cols-[minmax(0,1fr)_auto_auto]">
        <SearchField
          aria-label="Filter requests"
          placeholder="Filter by span, status or ID"
          containerClassName="min-w-0 flex-auto"
          value={query}
          onChange={(event) => filter(event.currentTarget.value)}
          onClear={() => filter("")}
        />
        <OptionSelect
          aria-label="Trace view"
          value={view}
          options={views}
          onValueChange={setView}
        />
        {embedded ? (
          <IconButton
            label="Clear traces"
            disabled={!rows.length}
            onClick={() => {
              filter("");
              clearRequestTraces();
            }}
          >
            <Trash2 />
          </IconButton>
        ) : null}
      </div>
      <div className="grid grid-cols-[repeat(auto-fit,minmax(6rem,1fr))] gap-2">
        {[
          ["Spans", filtered.length],
          ["Failures", summary.failureCount],
          ["Slow spans", summary.slowSpanCount],
          ["Canceled", summary.interruptionCount],
          ["Parse errors", summary.parseErrorCount],
        ].map(([label, count]) => (
          <div className="flex flex-col" key={label}>
            <Text size="caption" tone="muted">
              {label}
            </Text>
            <Text size="page" weight="semibold" className="tabular-nums">
              {count}
            </Text>
          </div>
        ))}
      </div>
      {!(groups ?? visible).length ? (
        <Text tone="muted">
          {rows.length
            ? "No requests match this view."
            : "No requests recorded in this window yet."}
        </Text>
      ) : groups ? (
        <RowGroups
          rows={groups}
          top={view === "top"}
          onInspect={(name) => {
            setView("recent");
            filter(name);
          }}
        />
      ) : (
        <TraceTable rows={visible} />
      )}
      {view === "recent" && filtered.length > limit && (
        <Button variant="quiet" className="self-center" onClick={() => setLimit(limit + 20)}>
          Show older requests
        </Button>
      )}
    </div>
  );

  if (embedded) {
    return (
      <Surface tone="faint" edge="hairline" radius="lg" className="p-3">
        {content}
      </Surface>
    );
  }

  return (
    <Section
      title="Request traces"
      description={`The last ${requestTraceLimit} Misty API requests for this window stay in memory. Copy a trace ID to match a request with server logs. Slow requests take at least one second.`}
      action={{
        label: "Clear traces",
        icon: Trash2,
        disabled: !rows.length,
        onSelect: () => {
          filter("");
          clearRequestTraces();
        },
      }}
    >
      {content}
    </Section>
  );
}
