import { useEffect, useState } from "react";
import { Plus, Trash2 } from "lucide-react";
import {
  Button,
  FieldError,
  IconButton,
  Input,
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
  Text,
  notify,
} from "@misty-ui/desktop";
import { DesktopSettingsRow as SettingsRow } from "@features/settings/components/DesktopSettingsUI";
import { hasTauriInternals } from "@shared/platform/tauri";
import { invoke } from "@api/native/invoke";

export interface ShellConfig {
  program?: string | null;
  args: string[];
  wslDistro?: string | null;
  env: Record<string, string>;
}

interface DetectedShell {
  id: string;
  label: string;
  program: string;
  wslDistro?: string | null;
}

const DEFAULT_VALUE = "__system_default__";
const CUSTOM_VALUE = "__custom__";

export function ShellSettingsSection() {
  const [config, setConfig] = useState<ShellConfig>({
    program: null,
    args: [],
    wslDistro: null,
    env: {},
  });
  const [detected, setDetected] = useState<DetectedShell[]>([]);
  const [customProgram, setCustomProgram] = useState("");
  const [argsDraft, setArgsDraft] = useState("");
  const [newEnvKey, setNewEnvKey] = useState("");
  const [newEnvVal, setNewEnvVal] = useState("");
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (!hasTauriInternals()) return;
    let active = true;
    void Promise.all([
      invoke<ShellConfig>("shell_config_get"),
      invoke<DetectedShell[]>("shell_config_detect"),
    ])
      .then(([loaded, shells]) => {
        if (!active) return;
        setConfig(loaded);
        setDetected(shells);
        setCustomProgram(loaded.program ?? "");
        setArgsDraft((loaded.args ?? []).join(" "));
      })
      .catch(() => undefined);
    return () => {
      active = false;
    };
  }, []);

  if (!hasTauriInternals()) return null;

  const persist = async (next: ShellConfig) => {
    setSaving(true);
    setError(null);
    try {
      const saved = await invoke<ShellConfig>("shell_config_save", { config: next });
      setConfig(saved);
      setCustomProgram(saved.program ?? "");
      setArgsDraft((saved.args ?? []).join(" "));
      notify({ message: "Shell settings saved for new terminals." });
    } catch (cause) {
      const msg = cause instanceof Error ? cause.message : String(cause);
      setError(msg);
      notify({ tone: "error", message: msg });
    } finally {
      setSaving(false);
    }
  };

  const matchedDetected = detected.find((item) =>
    config.wslDistro
      ? item.wslDistro === config.wslDistro
      : Boolean(config.program && item.program === config.program),
  );
  const selectValue = config.wslDistro
    ? (matchedDetected?.id ?? CUSTOM_VALUE)
    : !config.program
      ? DEFAULT_VALUE
      : (matchedDetected?.id ?? CUSTOM_VALUE);

  const envEntries = Object.entries(config.env ?? {});

  const addEnvRow = () => {
    const key = newEnvKey.trim();
    if (!key || key.includes("=")) return;
    const next: ShellConfig = {
      ...config,
      env: { ...(config.env ?? {}), [key]: newEnvVal },
    };
    setNewEnvKey("");
    setNewEnvVal("");
    void persist(next);
  };

  const removeEnvRow = (key: string) => {
    const nextEnv = { ...(config.env ?? {}) };
    delete nextEnv[key];
    void persist({ ...config, env: nextEnv });
  };

  return (
    <>
      <SettingsRow
        label="Terminal shell"
        description="Choose the shell program (including WSL distributions on Windows) or provide a custom executable path for new terminals on this computer."
      >
        <div className="flex flex-col gap-2">
          <Select
            value={selectValue}
            disabled={saving}
            onValueChange={(value) => {
              if (value === DEFAULT_VALUE) {
                void persist({ ...config, program: null, wslDistro: null });
              } else if (value === CUSTOM_VALUE) {
                setCustomProgram(config.program ?? "");
              } else {
                const chosen = detected.find((item) => item.id === value);
                if (chosen) {
                  void persist({
                    ...config,
                    program: chosen.program,
                    wslDistro: chosen.wslDistro ?? null,
                  });
                }
              }
            }}
          >
            <SelectTrigger aria-label="Terminal shell" className="w-60">
              <SelectValue />
            </SelectTrigger>
            <SelectContent>
              <SelectItem value={DEFAULT_VALUE} label="System login shell" />
              {detected.map((item) => (
                <SelectItem
                  key={item.id}
                  value={item.id}
                  label={`${item.label} (${item.program})`}
                />
              ))}
              <SelectItem value={CUSTOM_VALUE} label="Custom shell path…" />
            </SelectContent>
          </Select>
          {selectValue === CUSTOM_VALUE ? (
            <div className="flex items-center gap-1.5">
              <Input
                aria-label="Custom shell path"
                value={customProgram}
                placeholder="/opt/homebrew/bin/fish"
                disabled={saving}
                onChange={(e) => setCustomProgram(e.target.value)}
                onBlur={() => {
                  if (customProgram.trim() !== (config.program ?? "")) {
                    void persist({
                      ...config,
                      program: customProgram.trim() || null,
                      wslDistro: null,
                    });
                  }
                }}
              />
            </div>
          ) : null}
        </div>
      </SettingsRow>
      <SettingsRow
        label="Shell startup flags"
        description="Space-separated flags passed to the shell on launch (leave blank for Misty's default login shell flags)."
      >
        <Input
          aria-label="Shell startup flags"
          value={argsDraft}
          placeholder="e.g. -l -i"
          disabled={saving}
          onChange={(e) => setArgsDraft(e.target.value)}
          onBlur={() => {
            const parsed = argsDraft
              .split(/\s+/)
              .map((s) => s.trim())
              .filter(Boolean);
            if (parsed.join(" ") !== (config.args ?? []).join(" ")) {
              void persist({ ...config, args: parsed });
            }
          }}
        />
      </SettingsRow>
      <SettingsRow
        label="Host environment variables"
        description="Extra KEY=VALUE entries passed to new terminals on this computer only (never synced)."
      >
        <div className="flex w-full max-w-sm flex-col gap-2">
          {envEntries.map(([k, v]) => (
            <div key={k} className="flex items-center justify-between gap-2">
              <Text size="caption" full>
                {`${k}=${v}`}
              </Text>
              <IconButton label={`Remove ${k}`} disabled={saving} onClick={() => removeEnvRow(k)}>
                <Trash2 />
              </IconButton>
            </div>
          ))}
          <div className="flex items-center gap-1.5">
            <Input
              aria-label="Environment variable name"
              value={newEnvKey}
              placeholder="KEY"
              disabled={saving}
              onChange={(e) => setNewEnvKey(e.target.value)}
            />
            <Input
              aria-label="Environment variable value"
              value={newEnvVal}
              placeholder="value"
              disabled={saving}
              onChange={(e) => setNewEnvVal(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === "Enter") {
                  e.preventDefault();
                  addEnvRow();
                }
              }}
            />
            <Button
              variant="secondary"
              size="sm"
              icon={Plus}
              disabled={saving || !newEnvKey.trim()}
              onClick={addEnvRow}
            >
              Add
            </Button>
          </div>
          {error ? <FieldError message={error} /> : null}
        </div>
      </SettingsRow>
    </>
  );
}
