import { useCallback, useEffect, useRef, useState } from "react";
import { AlertTriangle, RotateCcw, X } from "lucide-react";
import { Badge, Button, Spinner, Text, Textarea, notify } from "@misty-ui/desktop";
import { filesAPI } from "@/features/agents/context-panel/files/filesApi";
import { checkoutChanged } from "@/shared/lib/checkoutUpdates";

type SaveState = "loading" | "saved" | "dirty" | "saving" | "conflict" | "error";

export function InlineDiffEditor({
  filePath,
  displayPath,
  rootPath,
  onSaved,
  onClose,
}: {
  filePath: string;
  displayPath: string;
  rootPath?: string;
  onSaved?: () => void;
  onClose(): void;
}) {
  const [content, setContent] = useState("");
  const [diskBase, setDiskBase] = useState("");
  const [diskConflict, setDiskConflict] = useState<string | null>(null);
  const [state, setState] = useState<SaveState>("loading");
  const [errorMsg, setErrorMsg] = useState<string | null>(null);
  const timerRef = useRef<number | null>(null);
  const contentRef = useRef(content);
  const diskBaseRef = useRef(diskBase);
  contentRef.current = content;
  diskBaseRef.current = diskBase;

  const loadFromDisk = useCallback(async () => {
    setState("loading");
    setErrorMsg(null);
    setDiskConflict(null);
    try {
      const file = await filesAPI.readFile(filePath);
      if (file.kind !== "text" || file.text === null) {
        setErrorMsg("Only text files can be edited inline.");
        setState("error");
        return;
      }
      setContent(file.text);
      setDiskBase(file.text);
      setState("saved");
    } catch (cause) {
      setErrorMsg(cause instanceof Error ? cause.message : String(cause));
      setState("error");
    }
  }, [filePath]);

  useEffect(() => {
    void loadFromDisk();
    return () => {
      if (timerRef.current !== null) window.clearTimeout(timerRef.current);
    };
  }, [loadFromDisk]);

  const flushSave = useCallback(
    async (forceOverwrite = false) => {
      const nextText = contentRef.current;
      if (!forceOverwrite && nextText === diskBaseRef.current) {
        setState("saved");
        return;
      }
      setState("saving");
      setErrorMsg(null);
      try {
        if (!forceOverwrite) {
          const latest = await filesAPI.readFile(filePath);
          if (
            latest.kind === "text" &&
            latest.text !== null &&
            latest.text !== diskBaseRef.current
          ) {
            setDiskConflict(latest.text);
            setState("conflict");
            return;
          }
        }
        await filesAPI.writeFile(filePath, nextText);
        setDiskBase(nextText);
        setDiskConflict(null);
        setState("saved");
        if (rootPath) checkoutChanged(rootPath);
        onSaved?.();
      } catch (cause) {
        const message = cause instanceof Error ? cause.message : String(cause);
        setErrorMsg(message);
        setState("error");
        notify({ tone: "error", message });
      }
    },
    [filePath, onSaved, rootPath],
  );

  const handleChange = (next: string) => {
    setContent(next);
    setState(next === diskBaseRef.current ? "saved" : "dirty");
    if (timerRef.current !== null) window.clearTimeout(timerRef.current);
    if (next !== diskBaseRef.current) {
      timerRef.current = window.setTimeout(() => {
        void flushSave(false);
      }, 750);
    }
  };

  return (
    <div className="flex flex-col gap-2 border-t border-[var(--workbench-divider)] bg-row-hover/60 p-3">
      <div className="flex items-center justify-between gap-2">
        <div className="flex min-w-0 items-center gap-2">
          <Text size="caption" weight="medium" full>
            Editing {displayPath}
          </Text>
          {state === "saving" ? (
            <Spinner label="Saving" size="sm" />
          ) : state === "conflict" ? (
            <Badge tone="red">
              <AlertTriangle aria-hidden="true" />
              Changed on disk
            </Badge>
          ) : state === "error" ? (
            <Badge tone="red">Save failed</Badge>
          ) : null}
        </div>
        <div className="flex items-center gap-1.5">
          {state === "dirty" || state === "error" ? (
            <Button variant="secondary" size="sm" onClick={() => void flushSave(false)}>
              Save now
            </Button>
          ) : null}
          <Button variant="quiet" size="sm" icon={X} onClick={onClose}>
            Done
          </Button>
        </div>
      </div>

      {state === "conflict" && diskConflict !== null ? (
        <div className="flex items-center justify-between gap-2 rounded-[var(--radius-sm)] border-[length:var(--hairline)] border-tone-amber/50 bg-tone-amber/10 px-3 py-2">
          <Text size="caption" wrap>
            This file changed on disk since you started editing. Choose which version to keep:
          </Text>
          <div className="flex shrink-0 items-center gap-1.5">
            <Button
              variant="secondary"
              size="sm"
              icon={RotateCcw}
              onClick={() => {
                setContent(diskConflict);
                setDiskBase(diskConflict);
                setDiskConflict(null);
                setState("saved");
              }}
            >
              Reload disk
            </Button>
            <Button variant="primary" size="sm" onClick={() => void flushSave(true)}>
              Keep mine
            </Button>
          </div>
        </div>
      ) : null}

      {errorMsg ? (
        <Text size="caption" className="text-tone-red" wrap>
          {errorMsg}
        </Text>
      ) : null}

      <Textarea
        variant="code"
        aria-label={`Inline editor for ${displayPath}`}
        value={content}
        disabled={state === "loading"}
        rows={Math.min(24, Math.max(8, content.split("\n").length + 1))}
        onChange={(event) => handleChange(event.target.value)}
        onBlur={() => {
          if (state === "dirty") void flushSave(false);
        }}
      />
    </div>
  );
}
