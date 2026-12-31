import { useEffect, useState } from "react";
import { History, RotateCcw } from "lucide-react";
import { Button, CodeBlock, Text, notify } from "@misty-ui/desktop";
import {
  buildSimpleLineDiff,
  readSkillHistory,
  recordSkillVersion,
  type SkillVersionEntry,
} from "./skillStore";

export function SkillHistorySection({
  skillId,
  skillName,
  currentContent,
  versionTick = 0,
  onRestore,
}: {
  skillId: string;
  skillName: string;
  currentContent: string;
  versionTick?: number;
  onRestore(content: string): Promise<void>;
}) {
  const [history, setHistory] = useState<SkillVersionEntry[]>(() => readSkillHistory(skillId));
  const [selectedVer, setSelectedVer] = useState<SkillVersionEntry | null>(null);
  const [restoring, setRestoring] = useState(false);

  useEffect(() => {
    setHistory(readSkillHistory(skillId));
    setSelectedVer(null);
  }, [skillId, versionTick]);

  const restore = async (entry: SkillVersionEntry) => {
    setRestoring(true);
    try {
      recordSkillVersion(skillId, currentContent, "Before restore");
      await onRestore(entry.content);
      setHistory(recordSkillVersion(skillId, entry.content, `Restored v${entry.version}`));
      setSelectedVer(null);
      notify({ message: `Restored ${skillName} to v${entry.version}.` });
    } catch (cause) {
      notify({ tone: "error", message: cause instanceof Error ? cause.message : String(cause) });
    } finally {
      setRestoring(false);
    }
  };

  if (history.length === 0) return null;

  return (
    <div className="flex flex-col gap-2 border-t border-[var(--workbench-divider)] pt-3">
      <div className="flex items-center gap-1.5">
        <Text bare tone="muted">
          <History aria-hidden="true" />
        </Text>
        <Text size="caption" weight="medium">
          Version history ({history.length})
        </Text>
      </div>
      <div className="flex max-h-32 flex-col gap-1 overflow-y-auto">
        {history.map((entry) => (
          <div
            key={entry.version}
            className="flex items-center justify-between gap-2 rounded-[var(--radius-sm)] border border-[var(--workbench-divider)] px-2.5 py-1.5"
          >
            <div className="min-w-0">
              <Text size="caption" weight="medium">
                v{entry.version}, {entry.note}
              </Text>
              <Text size="micro" tone="muted">
                {new Date(entry.savedAt).toLocaleString()}
              </Text>
            </div>
            <div className="flex shrink-0 items-center gap-1">
              <Button
                variant="quiet"
                size="sm"
                onClick={() =>
                  setSelectedVer((cur) => (cur?.version === entry.version ? null : entry))
                }
              >
                {selectedVer?.version === entry.version ? "Hide diff" : "Diff"}
              </Button>
              <Button
                variant="secondary"
                size="sm"
                icon={RotateCcw}
                disabled={restoring}
                onClick={() => void restore(entry)}
              >
                Restore
              </Button>
            </div>
          </div>
        ))}
      </div>
      {selectedVer ? (
        <div className="max-h-48 overflow-auto rounded-[var(--radius-sm)]">
          <CodeBlock code={buildSimpleLineDiff(selectedVer.content, currentContent)} />
        </div>
      ) : null}
    </div>
  );
}
