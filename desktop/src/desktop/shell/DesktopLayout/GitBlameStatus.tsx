import { GitCommitHorizontal } from "lucide-react";
import { lazy, Suspense, useEffect, useState } from "react";
import {
  Button,
  OverflowFadeText,
  Popover,
  PopoverContent,
  PopoverTrigger,
  Text,
  Tooltip,
} from "@misty/ui";
import {
  readLineBlame,
  useAgentAccountId,
  useFocusedLine,
  type FocusedLine,
  type LineBlame,
} from "@/features/agents";
import { useSpaceWindowStore, activeLayoutView, useWorkspaceStore } from "@/features/app-windows";
import { hasTauriInternals } from "@/shared/platform/tauri";

const GitBlameChange = lazy(() =>
  import("./GitBlameChange").then((m) => ({ default: m.GitBlameChange })),
);

export function GitBlameStatus() {
  const focus = useFocusedLine((s) => s.current);
  const id = useSpaceWindowStore((s) => s.identity.spaceId);
  const account = useAgentAccountId();
  const view = useWorkspaceStore((s) => activeLayoutView(s.layout)?.id);
  if (
    !focus ||
    !hasTauriInternals() ||
    id !== focus.spaceId ||
    account !== focus.account ||
    (focus.viewId && focus.viewId !== view)
  )
    return null;
  if (focus.dirty)
    return (
      <Text size="caption" tone="muted">
        Unsaved changes
      </Text>
    );
  return <LineStatus key={JSON.stringify(focus)} focus={focus} />;
}

function LineStatus({ focus }: { focus: FocusedLine }) {
  const [info, setInfo] = useState<LineBlame | null>(null);
  const [requested, setRequested] = useState<string | null>(null);
  const open = requested !== null;
  const [problem, setProblem] = useState("");
  useEffect(() => {
    let cancelled = false;
    const timer = window.setTimeout(
      () => {
        void readLineBlame(focus, open).then(
          (result) => {
            if (cancelled) return;
            if (requested && (result?.kind !== "commit" || result.oid !== requested)) {
              setRequested(null);
              setInfo(null);
              return;
            }
            setInfo(result);
            if (open && result?.kind === "commit" && !result.change)
              setProblem("No file comparison is available for this commit.");
          },
          () => {
            if (!cancelled && open) setProblem("Couldn’t read this change.");
          },
        );
      },
      open ? 0 : 300,
    );
    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [focus, open, requested]);
  if (!info) return null;
  if (info.kind === "modified")
    return (
      <Text size="caption" tone="muted">
        Uncommitted changes
      </Text>
    );
  const date = new Date(info.time * 1000).toLocaleDateString();
  return (
    <Popover
      open={open}
      onOpenChange={(next) => {
        setProblem("");
        setRequested(next ? info.oid : null);
      }}
    >
      <Tooltip content={`${info.author} (${date}) — ${info.summary}`}>
        <PopoverTrigger asChild>
          <Button
            variant="quiet"
            icon={GitCommitHorizontal}
            aria-label={`Git blame: ${info.author}, ${date}`}
          >
            <OverflowFadeText className="max-w-44">{info.author}</OverflowFadeText>
          </Button>
        </PopoverTrigger>
      </Tooltip>
      <PopoverContent
        side="top"
        align="end"
        style={{
          width: "44rem",
          maxHeight: "min(65vh, var(--radix-popover-content-available-height))",
        }}
      >
        <Text weight="semibold" wrap>
          {info.summary}
        </Text>
        <Text tone="muted" size="meta">{`${info.author} (${date})  ${info.oid.slice(0, 8)}`}</Text>
        {info.change && (
          <Suspense fallback={null}>
            <GitBlameChange change={info.change} />
          </Suspense>
        )}
        {problem && (
          <Text size="meta" tone="muted" wrap>
            {problem}
          </Text>
        )}
      </PopoverContent>
    </Popover>
  );
}
