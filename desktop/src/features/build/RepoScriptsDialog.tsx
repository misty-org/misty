import { useEffect, useState } from "react";
import {
  Button,
  ChoiceGroup,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  Field,
  FieldError,
  Input,
  PaneLoading,
  Text,
  notify,
} from "@misty-ui/desktop";
import { invoke } from "@api/native/invoke";
import { trustScriptConfig } from "./scriptTrust";
import { failureText } from "./worktrees";

export interface OsScriptOverride {
  default?: string;
  macos?: string;
  linux?: string;
  windows?: string;
}

export interface MistyJsonScriptsByOs {
  setup?: OsScriptOverride;
  dev?: OsScriptOverride;
  settle?: OsScriptOverride;
}

interface RepoConfigResponse {
  sourceFile?: string | null;
  sha256?: string | null;
  scripts?: { setup?: string | null; dev?: string | null; settle?: string | null };
  scriptsByOs?: MistyJsonScriptsByOs;
}

type OsTab = "default" | "macos" | "linux" | "windows";
type ScriptSlot = "setup" | "dev" | "settle";

const OS_TABS: readonly { value: OsTab; label: string }[] = [
  { value: "default", label: "Default" },
  { value: "macos", label: "macOS" },
  { value: "linux", label: "Linux" },
  { value: "windows", label: "Windows" },
];

function currentOsKey(): Exclude<OsTab, "default"> {
  if (typeof navigator !== "undefined") {
    const ua = `${navigator.platform ?? ""} ${navigator.userAgent ?? ""}`.toLowerCase();
    if (ua.includes("win")) return "windows";
    if (ua.includes("linux")) return "linux";
  }
  return "macos";
}

export function RepoScriptsDialog({
  open,
  scope,
  repoPath,
  repoName,
  onClose,
}: {
  open: boolean;
  scope: string;
  repoPath: string;
  repoName: string;
  onClose(): void;
}) {
  const [osTab, setOsTab] = useState<OsTab>("default");
  const [loading, setLoading] = useState(false);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [draft, setDraft] = useState<MistyJsonScriptsByOs>({});

  useEffect(() => {
    if (!open || !repoPath) return;
    let active = true;
    setLoading(true);
    setError(null);
    setOsTab("default");
    void invoke<RepoConfigResponse | null>("project_misty_json_read", { folder: repoPath })
      .then((cfg) => {
        if (!active) return;
        const byOs: MistyJsonScriptsByOs = {
          setup:
            cfg?.scriptsByOs?.setup ??
            (cfg?.scripts?.setup ? { default: cfg.scripts.setup } : undefined),
          dev:
            cfg?.scriptsByOs?.dev ?? (cfg?.scripts?.dev ? { default: cfg.scripts.dev } : undefined),
          settle:
            cfg?.scriptsByOs?.settle ??
            (cfg?.scripts?.settle ? { default: cfg.scripts.settle } : undefined),
        };
        setDraft(byOs);
      })
      .catch((cause) => {
        if (active) setError(failureText(cause));
      })
      .finally(() => {
        if (active) setLoading(false);
      });
    return () => {
      active = false;
    };
  }, [open, repoPath]);

  const valueOf = (slot: ScriptSlot, tab: OsTab) => draft[slot]?.[tab] ?? "";
  const setValueOf = (slot: ScriptSlot, tab: OsTab, value: string) => {
    setDraft((prev) => ({
      ...prev,
      [slot]: {
        ...prev[slot],
        [tab]: value,
      },
    }));
  };

  const thisOs = currentOsKey();
  const effectiveOf = (slot: ScriptSlot) => {
    const osVal = draft[slot]?.[thisOs]?.trim();
    if (osVal) return osVal;
    return draft[slot]?.default?.trim() || "";
  };

  const save = async () => {
    if (saving || !repoPath) return;
    setSaving(true);
    setError(null);
    try {
      const saved = await invoke<RepoConfigResponse>("project_misty_json_write_scripts", {
        folder: repoPath,
        scripts: draft,
      });
      if (saved?.sha256) {
        await trustScriptConfig(
          scope,
          repoPath,
          saved.sourceFile || "misty.json",
          saved.sha256,
        ).catch(() => undefined);
      }
      notify({ message: `Saved repository scripts in ${repoName}/misty.json.` });
      onClose();
    } catch (cause) {
      setError(failureText(cause));
    } finally {
      setSaving(false);
    }
  };

  return (
    <Dialog open={open} onOpenChange={(next) => !next && !saving && onClose()}>
      <DialogContent size="md">
        <DialogHeader>
          <DialogTitle>Repository scripts — {repoName}</DialogTitle>
        </DialogHeader>
        <DialogBody>
          {loading ? (
            <PaneLoading label="Reading misty.json" />
          ) : (
            <div className="flex flex-col gap-3">
              <Text size="meta" tone="muted" wrap>
                Configure commands saved in misty.json. Platform tabs override Default on that
                operating system.
              </Text>
              <ChoiceGroup<OsTab>
                label="Operating system"
                value={osTab}
                onChange={(next) => setOsTab(next)}
                options={OS_TABS.map((t) => ({ value: t.value, label: t.label }))}
              />
              <Field
                label="Setup script"
                hint={
                  osTab === "default"
                    ? "Runs in every new worktree before the first prompt."
                    : `Overrides Default on ${OS_TABS.find((t) => t.value === osTab)?.label}. Leave blank to use Default.`
                }
              >
                <Input
                  value={valueOf("setup", osTab)}
                  placeholder={
                    osTab === "default"
                      ? "e.g. npm install"
                      : valueOf("setup", "default") || "Inherits Default"
                  }
                  disabled={saving}
                  onChange={(e) => setValueOf("setup", osTab, e.target.value)}
                />
              </Field>
              <Field label="Dev / run script" hint="Quick run command shown in repository actions.">
                <Input
                  value={valueOf("dev", osTab)}
                  placeholder={
                    osTab === "default"
                      ? "e.g. npm run dev"
                      : valueOf("dev", "default") || "Inherits Default"
                  }
                  disabled={saving}
                  onChange={(e) => setValueOf("dev", osTab, e.target.value)}
                />
              </Field>
              <Field
                label="Settle / archive script"
                hint="Runs before a worktree is archived or removed."
              >
                <Input
                  value={valueOf("settle", osTab)}
                  placeholder={
                    osTab === "default"
                      ? "e.g. rm -rf .turbo"
                      : valueOf("settle", "default") || "Inherits Default"
                  }
                  disabled={saving}
                  onChange={(e) => setValueOf("settle", osTab, e.target.value)}
                />
              </Field>
              <div className="rounded-[var(--radius-md)] border-[length:var(--hairline)] border-[var(--workbench-divider)] bg-row-hover px-3 py-2">
                <Text size="caption" tone="muted" wrap>
                  Active on this computer ({thisOs}):{" "}
                  {effectiveOf("setup") ? `setup: ${effectiveOf("setup")}` : "no setup script"}
                </Text>
              </div>
              {error ? <FieldError message={error} /> : null}
            </div>
          )}
        </DialogBody>
        <DialogFooter>
          <Button variant="secondary" disabled={saving} onClick={onClose}>
            Cancel
          </Button>
          <Button variant="primary" disabled={loading || saving} onClick={() => void save()}>
            Save
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
