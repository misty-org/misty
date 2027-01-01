import { memo, useMemo, useState, type ReactNode } from "react";
import { CircleAlert, CornerDownRight, FileDiff, Terminal } from "lucide-react";
import {
  CodeDiff,
  CodeText,
  CopyButton,
  Pressable,
  Surface,
  Text,
  type CodeDiffLine,
  type CodeDiffLineKind,
} from "@misty-ui/desktop";
import { argsText, commandOf, resultText } from "@misty/agent-kit/progress/toolResult";
import {
  isEngineTool,
  toolKind,
  toolParts,
  type ToolKind,
} from "@misty/agent-kit/progress/toolWords";
import {
  computeDiffLines,
  isEditToolName,
  parseEditArgs,
  parsePatchLines,
  type DiffLine,
  type EditArgs,
} from "@misty/agent-kit/progress/editLineStats";

interface ToolPayloadViewerProps {
  toolName: string;
  path?: string | null;
  args?: unknown;
  result?: unknown;
}

function isBashTool(name: string): boolean {
  const lower =
    name
      .toLowerCase()
      .split(/__|[./:]/)
      .pop() ?? "";
  return (
    lower === "bash" ||
    lower === "sh" ||
    lower === "shell" ||
    lower === "terminal" ||
    lower.includes("command") ||
    lower.includes("exec")
  );
}

function PayloadFrame({ children }: { children: ReactNode }) {
  return (
    <Surface tone="page" edge="hairline" radius="lg" className="overflow-hidden">
      <Text as="div" bare tone="default">
        {children}
      </Text>
    </Surface>
  );
}

function PayloadHeader({ children }: { children: ReactNode }) {
  return (
    <Text
      as="div"
      bare
      size="caption"
      tone="muted"
      className="flex min-w-0 items-center gap-1.5 border-b py-1 pr-1.5 pl-2.5"
    >
      {children}
    </Text>
  );
}

const diffKind: Record<DiffLine["type"], CodeDiffLineKind> = {
  add: "add",
  del: "del",
  ctx: "context",
  header: "header",
};

const FileDiffViewer = memo(function FileDiffViewer({
  filePath,
  oldString,
  newString,
  content,
  patch,
}: EditArgs) {
  const diffLines = useMemo<DiffLine[]>(() => {
    if (patch) return parsePatchLines(patch);
    if (content !== undefined)
      return content.split("\n").map((text, index) => ({
        type: "add" as const,
        text,
        newLineNo: index + 1,
      }));
    return computeDiffLines(oldString, newString);
  }, [patch, content, oldString, newString]);
  const { addCount, delCount } = useMemo(() => {
    let add = 0;
    let del = 0;
    for (const line of diffLines) {
      if (line.type === "add") add++;
      else if (line.type === "del") del++;
    }
    return { addCount: add, delCount: del };
  }, [diffLines]);
  const copyText = newString ?? content ?? patch ?? oldString ?? "";
  const rows = useMemo<CodeDiffLine[]>(() => foldUnchanged(diffLines), [diffLines]);
  return (
    <PayloadFrame>
      <PayloadHeader>
        <FileDiff aria-hidden="true" />
        <Text tone="default" full>
          {filePath || "Edited file"}
        </Text>
        <LineCounts additions={addCount} deletions={delCount} />
        <CopyButton value={copyText} className="ml-auto" />
      </PayloadHeader>
      <div className="max-h-72 overflow-auto py-1">
        {rows.length === 0 ? (
          <Text wrap size="caption" tone="muted" className="px-3 py-1.5">
            No changes
          </Text>
        ) : (
          <CodeDiff label="Changes" lines={rows} />
        )}
      </div>
    </PayloadFrame>
  );
});

const KEEP_AROUND = 3;
const FOLD_FROM = 8;

function foldUnchanged(lines: DiffLine[]): CodeDiffLine[] {
  const rows: CodeDiffLine[] = [];
  let run: DiffLine[] = [];
  const flush = (atEnd: boolean) => {
    const start = rows.length === 0;
    if (run.length < FOLD_FROM) rows.push(...run.map(toRow));
    else {
      const head = start ? 0 : KEEP_AROUND;
      const tail = atEnd ? 0 : KEEP_AROUND;
      const hidden = run.length - head - tail;
      rows.push(...run.slice(0, head).map(toRow));
      rows.push({
        kind: "header",
        text: hidden === 1 ? "1 unchanged line" : `${hidden} unchanged lines`,
      });
      rows.push(...run.slice(run.length - tail).map(toRow));
    }
    run = [];
  };
  for (const line of lines) {
    if (line.type === "ctx") run.push(line);
    else {
      if (run.length) flush(false);
      rows.push(toRow(line));
    }
  }
  if (run.length) flush(true);
  return rows;
}

function toRow(line: DiffLine): CodeDiffLine {
  return {
    kind: diffKind[line.type],
    text: line.text,
    oldNumber: line.oldLineNo,
    newNumber: line.newLineNo,
  };
}

export function LineCounts({ additions, deletions }: { additions: number; deletions: number }) {
  if (!additions && !deletions) return null;
  return (
    <span className="inline-flex gap-1 tabular-nums">
      {additions > 0 && (
        <Text bare tone="added">
          +{additions}
        </Text>
      )}
      {deletions > 0 && (
        <Text bare tone="removed">
          -{deletions}
        </Text>
      )}
    </span>
  );
}

function PayloadOutput({ failed = false, children }: { failed?: boolean; children: ReactNode }) {
  return (
    <CodeText
      size="micro"
      tone={failed ? "failed" : "muted"}
      data-failed={failed || undefined}
      className="max-h-60 overflow-auto px-3 pt-1 pb-2 leading-normal"
    >
      {children}
    </CodeText>
  );
}

function ResultToggle({
  open,
  onToggle,
  failed,
}: {
  open: boolean;
  onToggle: () => void;
  failed: boolean;
}) {
  return (
    <Pressable
      wash="text"
      className="flex items-center gap-1 px-2.5 py-1 text-micro"
      aria-expanded={open}
      onClick={onToggle}
    >
      <CornerDownRight aria-hidden="true" />
      <span>Result</span>
      {failed && (
        <Text bare tone="failed" className="inline-flex items-center gap-0.5">
          <CircleAlert aria-hidden="true" />
          Failed
        </Text>
      )}
    </Pressable>
  );
}

const BashCommandViewer = memo(function BashCommandViewer({
  toolName,
  command,
  description,
  result,
}: {
  toolName: string;
  command: string;
  description?: string;
  result?: unknown;
}) {
  const [showResult, setShowResult] = useState(true);
  const formatted = useMemo(() => resultText(result), [result]);
  return (
    <PayloadFrame>
      <PayloadHeader>
        <Terminal aria-hidden="true" />
        <Text tone="default" full>
          {toolName}
        </Text>
        {description && (
          <Text full className="flex-1">
            {description}
          </Text>
        )}
        <CopyButton value={command} label="Copy command" className="ml-auto" />
      </PayloadHeader>
      <div className="flex items-start gap-2 px-3 py-2">
        <CodeText tone="muted" aria-hidden="true" className="leading-[1.55] select-none">
          $
        </CodeText>
        <CodeText className="flex-1 leading-[1.55]">{command}</CodeText>
      </div>
      {formatted && (
        <Text as="div" bare tone="muted" className="border-t">
          <ResultToggle
            open={showResult}
            onToggle={() => setShowResult(!showResult)}
            failed={formatted.isError}
          />
          {showResult && <PayloadOutput failed={formatted.isError}>{formatted.text}</PayloadOutput>}
        </Text>
      )}
    </PayloadFrame>
  );
});

const GenericToolViewer = memo(function GenericToolViewer({
  args,
  result,
}: {
  args?: unknown;
  result?: unknown;
}) {
  const [showResult, setShowResult] = useState(true);
  const formattedArgs = useMemo(() => argsText(args), [args]);
  const formatted = useMemo(() => resultText(result), [result]);
  if (!formattedArgs && !formatted) return null;
  return (
    <PayloadFrame>
      {formattedArgs && (
        <div>
          <Text
            as="div"
            bare
            tone="muted"
            className="flex items-center justify-between pt-0.5 pr-1.5 pl-2.5 text-micro"
          >
            <span>Parameters</span>
            <CopyButton value={formattedArgs} label="Copy parameters" />
          </Text>
          <PayloadOutput>{formattedArgs}</PayloadOutput>
        </div>
      )}
      {formatted && (
        <Text as="div" bare tone="muted" className="border-t">
          <ResultToggle
            open={showResult}
            onToggle={() => setShowResult(!showResult)}
            failed={formatted.isError}
          />
          {showResult && <PayloadOutput failed={formatted.isError}>{formatted.text}</PayloadOutput>}
        </Text>
      )}
    </PayloadFrame>
  );
});

/** What a look at something found: the file, search or page in full, then what it gave back. */
const FoundViewer = memo(function FoundViewer({
  about,
  path,
  result,
}: {
  about: string;
  /** The whole path, which its row shortens. */
  path?: string;
  result?: unknown;
}) {
  const found = useMemo(() => resultText(result), [result]);
  return (
    <PayloadFrame>
      {path || !found ? (
        <PayloadHeader>
          <Text tone="default" full>
            {path || about}
          </Text>
          <CopyButton value={found?.text || path || about} label="Copy" className="ml-auto" />
        </PayloadHeader>
      ) : null}
      {found ? <PayloadOutput failed={found.isError}>{found.text}</PayloadOutput> : null}
    </PayloadFrame>
  );
});

const looks = new Set<ToolKind>(["read", "search", "web", "skill"]);

export function hasToolPayload(args: unknown, result: unknown): boolean {
  return args != null || result != null;
}

export const ToolPayloadViewer = memo(function ToolPayloadViewer({
  toolName,
  path,
  args,
  result,
}: ToolPayloadViewerProps) {
  if (isEditToolName(toolName) || /edit|write|patch|diff/i.test(toolName)) {
    const editArgs = parseEditArgs(args);
    if (editArgs)
      return (
        <FileDiffViewer
          filePath={editArgs.filePath ?? path ?? undefined}
          oldString={editArgs.oldString}
          newString={editArgs.newString}
          content={editArgs.content}
          patch={editArgs.patch}
        />
      );
  }
  if (isBashTool(toolName)) {
    const bashArgs = commandOf(args);
    if (bashArgs)
      return (
        <BashCommandViewer
          toolName={toolName}
          command={bashArgs.command}
          description={bashArgs.description}
          result={result}
        />
      );
  }
  // Its one parameter is what the row already names, so only what it found is worth showing.
  const words = toolParts(toolName, false, args);
  if (words.named && isEngineTool(toolName) && looks.has(toolKind(toolName, args)))
    return <FoundViewer about={words.subject} path={path ?? undefined} result={result} />;
  return <GenericToolViewer args={args} result={result} />;
});
