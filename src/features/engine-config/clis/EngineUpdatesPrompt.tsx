import { useEffect, useState } from "react";
import { settingsBoolean, useSettingsStore } from "@/features/settings";
import { hasTauriInternals } from "@/shared/platform/tauri";
import {
  Button,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  ListRow,
  Mark,
  Text,
} from "@misty/ui";
import {
  ENGINE_NAMES,
  OFFERED_ENGINES,
  type EngineId,
} from "@/features/engine-config/channels/engines";
import { cliAPI, listenCliBackgroundUpdates, type CliVersionStatus } from "./api";
import { hasCliUpdate, noteBackgroundUpdate, noteCliStatus } from "./use_cli_version_status";

const startDelayMs = 15_000;
const quietMs = 6 * 60 * 60_000;
const checkedKey = "misty.engines.updatesChecked:v1";

function claimCheck(): boolean {
  try {
    const at = Number(localStorage.getItem(checkedKey) ?? 0);
    if (Date.now() - at < quietMs) return false;
    localStorage.setItem(checkedKey, String(Date.now()));
    return true;
  } catch {
    return true;
  }
}

export function updateEnginesWhenIdle(engines: readonly string[]) {
  for (const engine of engines)
    noteBackgroundUpdate({ engine, phase: "waiting", error: null, status: null });
  return cliAPI.updateWhenIdle(engines).catch(() => undefined);
}

export function EngineUpdatesPrompt({ accountScope }: { accountScope: string }) {
  const enabled = useSettingsStore((s) =>
    settingsBoolean(s.settings?.document ?? {}, "general", "auto_update_enabled", true),
  );
  const [behind, setBehind] = useState<CliVersionStatus[]>([]);

  useEffect(() => {
    if (!hasTauriInternals()) return;
    let closed = false;
    let stop: (() => void) | null = null;
    void listenCliBackgroundUpdates(noteBackgroundUpdate).then((unlisten) => {
      if (closed) unlisten();
      else stop = unlisten;
    });
    void cliAPI
      .updateStates()
      .then((states) => {
        if (!closed) for (const state of states) noteBackgroundUpdate(state);
      })
      .catch(() => undefined);
    return () => {
      closed = true;
      stop?.();
    };
  }, []);

  useEffect(() => {
    if (!accountScope || !enabled || !hasTauriInternals()) return;
    let closed = false;
    const timer = setTimeout(() => {
      if (!claimCheck()) return;
      void Promise.all(
        OFFERED_ENGINES.map((engine) => cliAPI.status(engine).catch(() => null)),
      ).then((statuses) => {
        if (closed) return;
        for (const status of statuses) if (status) noteCliStatus(status);
        setBehind(statuses.filter((status): status is CliVersionStatus => hasCliUpdate(status)));
      });
    }, startDelayMs);
    return () => {
      closed = true;
      clearTimeout(timer);
    };
  }, [accountScope, enabled]);

  if (behind.length === 0) return null;
  const close = () => setBehind([]);
  const update = () => {
    void updateEnginesWhenIdle(behind.map((status) => status.engine));
    close();
  };
  return (
    <Dialog open onOpenChange={(open) => (open ? undefined : close())}>
      <DialogContent aria-describedby={undefined} size="md" layout="scroll">
        <DialogHeader>
          <DialogTitle>
            {behind.length === 1 ? "An engine update is available" : "Engine updates are available"}
          </DialogTitle>
        </DialogHeader>
        <DialogBody>
          {behind.map((status) => {
            const engine = status.engine as EngineId;
            return (
              <ListRow
                key={engine}
                leading={<Mark of={`engine:${engine}`} size="1em" />}
                label={ENGINE_NAMES[engine] ?? engine}
                trailing={
                  <Text tone="muted">
                    {`${status.localVersion ?? "?"} → ${status.latestVersion ?? "?"}`}
                  </Text>
                }
              />
            );
          })}
        </DialogBody>
        <DialogFooter>
          <Button variant="quiet" onClick={close}>
            Later
          </Button>
          <Button variant="primary" autoFocus onClick={update}>
            {behind.length === 1 ? "Update" : "Update all"}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
