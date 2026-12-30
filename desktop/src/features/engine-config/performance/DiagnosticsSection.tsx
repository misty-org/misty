import { useCallback, useEffect, useState } from "react";
import { Bug, Cpu, RefreshCw } from "lucide-react";
import { Button, CodeBlock, OptionSelect, Text, notify } from "@misty/ui";
import { invoke } from "@/native/invoke";
import { DesktopSettingsRow as Row, DesktopSettingsSection as Section } from "@/features/settings";
import { useProfileWindowStore, useSpaceWindowStore } from "@/features/app-windows";
import { useSignedInUserId } from "@/shared/lib/signed_in_account";
import { hasTauriInternals } from "@/shared/platform/tauri";
import { openReportProblemDialog } from "./ReportProblemDialog";
import { RequestTraces } from "./RequestTraces";
import { ResourceHistory } from "./ResourceHistory";

export function DiagnosticsSection() {
  const account = useSignedInUserId();
  const profile = useProfileWindowStore((state) => state.profile.id);
  const space = useSpaceWindowStore((state) => state.identity.spaceId);
  const key = JSON.stringify([account, profile, space]);

  const [logLevel, setLogLevel] = useState("info");
  const [logPath, setLogPath] = useState("");
  const [logLines, setLogLines] = useState<string[]>([]);
  const [loadingLogs, setLoadingLogs] = useState(false);
  const [snapshotting, setSnapshotting] = useState(false);

  const loadLogs = useCallback(async () => {
    if (!hasTauriInternals()) return;
    setLoadingLogs(true);
    try {
      const res = await invoke<{ path: string; level: string; lines: string[] }>(
        "app_read_log_tail",
        { lines: 100 },
      );
      setLogLevel(res.level || "info");
      setLogPath(res.path || "");
      setLogLines(res.lines ?? []);
    } catch {
      // Ignore if logs folder hasn't been written yet.
    } finally {
      setLoadingLogs(false);
    }
  }, []);

  useEffect(() => {
    void loadLogs();
  }, [loadLogs]);

  const updateLogLevel = async (next: string) => {
    setLogLevel(next);
    if (!hasTauriInternals()) return;
    try {
      const saved = await invoke<string>("app_log_level_set", { level: next });
      setLogLevel(saved);
      notify({ message: `Log level set to ${saved}.` });
    } catch (cause) {
      notify({ tone: "error", message: cause instanceof Error ? cause.message : String(cause) });
    }
  };

  const captureHeapSnapshot = async () => {
    setSnapshotting(true);
    try {
      const mem = (
        performance as unknown as {
          memory?: { usedJSHeapSize?: number; totalJSHeapSize?: number };
        }
      ).memory;
      const outPath = await invoke<string>("app_write_heap_snapshot", {
        jsHeapUsedBytes: mem?.usedJSHeapSize ?? null,
        jsHeapTotalBytes: mem?.totalJSHeapSize ?? null,
      });
      notify({ message: `Saved heap snapshot to ${outPath}` });
    } catch (cause) {
      notify({ tone: "error", message: cause instanceof Error ? cause.message : String(cause) });
    } finally {
      setSnapshotting(false);
    }
  };

  return (
    <>
      <RequestTraces key={"traces" + key} />
      <ResourceHistory key={"resources" + key} />
      <Section title="Logs &amp; diagnostics">
        <Row
          label="Log level"
          description="Controls diagnostic verbosity written to Misty's local log files."
        >
          <OptionSelect
            aria-label="Log level"
            value={logLevel}
            className="w-36"
            options={[
              { value: "error", label: "Error" },
              { value: "warn", label: "Warn" },
              { value: "info", label: "Info" },
              { value: "debug", label: "Debug" },
              { value: "trace", label: "Trace" },
            ]}
            onValueChange={(next) => void updateLogLevel(next)}
          />
        </Row>
        <Row
          label="Heap snapshot"
          description="Save process and JS heap metrics to a JSON file in Misty's logs folder."
        >
          <Button
            variant="secondary"
            icon={Cpu}
            disabled={snapshotting || !hasTauriInternals()}
            onClick={() => void captureHeapSnapshot()}
          >
            Capture heap snapshot
          </Button>
        </Row>
        <Row
          label="Crash &amp; app logs"
          description={logPath || "Reveal Misty's local log file in your file manager."}
        >
          <div className="flex items-center gap-2">
            <Button
              variant="quiet"
              icon={RefreshCw}
              disabled={loadingLogs}
              onClick={() => void loadLogs()}
            >
              Refresh tail
            </Button>
            <Button
              variant="secondary"
              onClick={() =>
                void invoke("app_reveal_crash_log").catch(() =>
                  notify({ message: "The log file couldn't be shown. Try again.", tone: "error" }),
                )
              }
            >
              Reveal log file
            </Button>
          </div>
        </Row>
        <div className="px-4 pb-3">
          {logLines.length > 0 ? (
            <div className="max-h-56 overflow-auto rounded-[var(--radius-sm)]">
              <CodeBlock code={logLines.join("\n")} />
            </div>
          ) : (
            <Text size="caption" tone="muted">
              Last 100 log lines will appear here once Misty writes diagnostic or crash log entries.
            </Text>
          )}
        </div>
        <Row
          label="Report a problem"
          description="Collect screenshots, a sanitized log tail, and a report ID to open a GitHub issue draft."
        >
          <Button variant="primary" icon={Bug} onClick={openReportProblemDialog}>
            Report a problem
          </Button>
        </Row>
      </Section>
    </>
  );
}
