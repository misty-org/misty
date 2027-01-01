import { useCallback, useEffect, useState } from "react";
import { DesktopSettingsRow, DesktopSettingsSection as Section } from "@features/settings";
import {
  Badge,
  Button,
  ErrorState,
  PaneLoading,
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
  Switch,
  notify,
} from "@misty-ui/desktop";
import type { ConfigurableEngineId } from "@features/agents/engine-config/channels/engines";
import { CliVersionDialog } from "@features/agents/engine-config/clis/CliVersionDialog";
import {
  CLI_MANAGE_CHANGED_EVENT,
  cliManageAPI,
  notifyCliManageChanged,
  type CliManageInfo,
} from "@api/native/cliManage";
import { errorText } from "@shared/lib/format";
import { EnvVarsDialog, ExtraArgsDialog } from "./CliLaunchConfigDialogs";
import { useEngineSettings } from "./api";
import { CustomModelsRow } from "./CustomModelsRow";
import { CodexHomeRow, PathText, ProgramPathRow } from "./ProgramPathRows";

const MODEL_LIST_TIMEOUT_OPTIONS = [60, 90, 120, 180] as const;

function useCliManageInfo(engine: string) {
  const [info, setInfo] = useState<CliManageInfo | null>(null);
  const [error, setError] = useState<string | null>(null);

  const reload = useCallback(async () => {
    try {
      const next = await cliManageAPI.info(engine);
      setInfo(next ?? null);
      setError(null);
    } catch (reason) {
      setError(errorText(reason));
    }
  }, [engine]);

  useEffect(() => {
    void reload();
    const onChanged = () => void reload();
    window.addEventListener(CLI_MANAGE_CHANGED_EVENT, onChanged);
    return () => window.removeEventListener(CLI_MANAGE_CHANGED_EVENT, onChanged);
  }, [reload]);

  return { info, setInfo, error, reload };
}

function ManagedVersionSummary(info: CliManageInfo): string {
  if (info.binarySource === "custom" && info.customBinaryPath) return "Custom path";
  if (info.binarySource === "system") {
    return info.systemBinaryPath ? "System PATH" : "Not found on PATH";
  }
  if (info.activeVersion) {
    return info.selectedVersion === "latest"
      ? `Managed latest (v${info.activeVersion})`
      : `Managed v${info.activeVersion}`;
  }
  return info.systemBinaryPath ? "System PATH" : "Not installed";
}

export function EngineProgramSection({ engine }: { engine: ConfigurableEngineId }) {
  const { settings, loadError, retry, save } = useEngineSettings();
  const { info, setInfo, reload } = useCliManageInfo(engine);
  const [versionsOpen, setVersionsOpen] = useState(false);
  const [argsOpen, setArgsOpen] = useState(false);
  const [envOpen, setEnvOpen] = useState(false);
  const [savingTimeout, setSavingTimeout] = useState(false);

  const sameForAll = info ? info.modelListTimeoutSecs === null : true;
  const currentTimeout = info ? info.effectiveModelListTimeoutSecs : 60;

  const updateTimeout = async (secs: number) => {
    if (!info) return;
    setSavingTimeout(true);
    try {
      const patch = sameForAll
        ? { sharedModelListTimeoutSecs: secs }
        : { modelListTimeoutSecs: secs };
      const next = await cliManageAPI.saveLaunchConfig(engine, patch);
      setInfo(next);
      notifyCliManageChanged();
    } catch (reason) {
      notify({ message: errorText(reason), tone: "error" });
    } finally {
      setSavingTimeout(false);
    }
  };

  const toggleSameForAll = async (checked: boolean) => {
    if (!info) return;
    setSavingTimeout(true);
    try {
      const next = await cliManageAPI.saveLaunchConfig(engine, {
        modelListTimeoutSecs: checked ? null : info.sharedModelListTimeoutSecs,
      });
      setInfo(next);
      notifyCliManageChanged();
    } catch (reason) {
      notify({ message: errorText(reason), tone: "error" });
    } finally {
      setSavingTimeout(false);
    }
  };

  return (
    <>
      <Section title="Program">
        {settings ? (
          <>
            {info?.managedSupported ? (
              <DesktopSettingsRow label="CLI version" description={info.installNote ?? undefined}>
                <PathText>{ManagedVersionSummary(info)}</PathText>
                <Button onClick={() => setVersionsOpen(true)}>Versions</Button>
              </DesktopSettingsRow>
            ) : null}
            {engine !== "codex" ? (
              <ProgramPathRow engine={engine} settings={settings} save={save} />
            ) : null}
            {engine === "codex" ? <CodexHomeRow settings={settings} save={save} /> : null}
            <DesktopSettingsRow
              label="Extra arguments"
              description="Additional flags appended when launching this CLI"
            >
              {info && info.extraArgs.length > 0 ? (
                <Badge variant="secondary">{info.extraArgs.length}</Badge>
              ) : null}
              <Button onClick={() => setArgsOpen(true)}>Edit</Button>
            </DesktopSettingsRow>
            <DesktopSettingsRow
              label="Environment variables"
              description="Per-provider Set or Unset environment variables (secrets sealed in keychain)"
            >
              {info && info.envVars.length > 0 ? (
                <Badge variant="secondary">{info.envVars.length}</Badge>
              ) : null}
              <Button onClick={() => setEnvOpen(true)}>Edit</Button>
            </DesktopSettingsRow>
            <CustomModelsRow engine={engine} settings={settings} save={save} />
          </>
        ) : loadError ? (
          <ErrorState
            inline
            title="Couldn't read the engine's settings"
            line={loadError}
            action={{ label: "Try again", onClick: retry }}
          />
        ) : (
          <PaneLoading label="Reading the engine's settings" inline />
        )}
      </Section>

      {info ? (
        <Section title="Model list">
          <DesktopSettingsRow
            label="Same for all providers"
            description="Share one model list timeout across providers using this switch"
          >
            <Switch
              aria-label="Same for all providers"
              checked={sameForAll}
              disabled={savingTimeout}
              onCheckedChange={(checked) => void toggleSameForAll(checked)}
            />
          </DesktopSettingsRow>
          <DesktopSettingsRow
            label="Timeout"
            description="How long Misty waits for this provider to return its model list"
          >
            <Select
              value={String(currentTimeout)}
              disabled={savingTimeout}
              onValueChange={(value) => void updateTimeout(Number(value))}
            >
              <SelectTrigger className="w-28" aria-label="Model list timeout">
                <SelectValue />
              </SelectTrigger>
              <SelectContent>
                {MODEL_LIST_TIMEOUT_OPTIONS.map((secs) => (
                  <SelectItem key={secs} value={String(secs)} label={`${secs} s`} />
                ))}
              </SelectContent>
            </Select>
          </DesktopSettingsRow>
        </Section>
      ) : null}

      {versionsOpen ? (
        <CliVersionDialog
          engine={engine}
          onChanged={() => void reload()}
          onClose={() => setVersionsOpen(false)}
        />
      ) : null}
      {argsOpen && info ? (
        <ExtraArgsDialog
          engine={engine}
          args={info.extraArgs}
          onSaved={setInfo}
          onClose={() => setArgsOpen(false)}
        />
      ) : null}
      {envOpen && info ? (
        <EnvVarsDialog
          engine={engine}
          entries={info.envVars}
          onSaved={setInfo}
          onClose={() => setEnvOpen(false)}
        />
      ) : null}
    </>
  );
}
