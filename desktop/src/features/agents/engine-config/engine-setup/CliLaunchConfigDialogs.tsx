import { KeyRound, Plus, X } from "lucide-react";
import { useState } from "react";
import {
  AgentLogo,
  Badge,
  Button,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  EmptyState,
  FieldError,
  IconButton,
  Input,
  ListRow,
  RowGroup,
  RowTools,
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
  Switch,
  Text,
  Tooltip,
} from "@misty-ui/desktop";
import {
  cliManageAPI,
  notifyCliManageChanged,
  type CliManageInfo,
  type EnvEntryInput,
  type EnvEntryMode,
  type EnvEntryView,
} from "@api/native/cliManage";
import { notifyCliConfigChanged } from "@features/agents/engine-config/channels/providers";
import { engineName } from "@features/agents/engine-config/channels/engines";
import { errorText } from "@shared/lib/format";

function looksSecretName(name: string): boolean {
  const upper = name.toUpperCase();
  return (
    ["KEY", "TOKEN", "SECRET", "PASSWORD", "CREDENTIAL", "AUTH", "COOKIE", "PRIVATE"].some((word) =>
      upper.includes(word),
    ) && !upper.endsWith("_FILE_DESCRIPTOR")
  );
}

export function ExtraArgsDialog({
  engine,
  args,
  onSaved,
  onClose,
}: {
  engine: string;
  args: string[];
  onSaved: (next: CliManageInfo) => void;
  onClose: () => void;
}) {
  const name = engineName(engine);
  const [draft, setDraft] = useState<string[]>(args);
  const [adding, setAdding] = useState("");
  const [error, setError] = useState("");
  const [saving, setSaving] = useState(false);

  const add = () => {
    const trimmed = adding.trim();
    if (!trimmed) return;
    setDraft((prev) => [...prev, trimmed]);
    setAdding("");
    setError("");
  };

  const commit = async () => {
    setSaving(true);
    setError("");
    try {
      const next = await cliManageAPI.saveLaunchConfig(engine, { extraArgs: draft });
      notifyCliManageChanged();
      notifyCliConfigChanged();
      onSaved(next);
      onClose();
    } catch (reason) {
      setError(errorText(reason));
    } finally {
      setSaving(false);
    }
  };

  return (
    <Dialog open onOpenChange={(next) => (next ? undefined : onClose())}>
      <DialogContent aria-describedby={undefined} size="md">
        <DialogHeader>
          <DialogTitle>
            <span className="inline-flex items-center gap-2">
              <AgentLogo agent={engine} name={name} />
              <span>{name} extra arguments</span>
            </span>
          </DialogTitle>
        </DialogHeader>
        <DialogBody className="grid gap-3">
          <Text size="meta" tone="muted" wrap>
            Each entry is passed directly as one CLI argument when Misty launches this agent.
          </Text>
          <RowGroup>
            {draft.length === 0 ? (
              <EmptyState inline line="No extra arguments" />
            ) : (
              draft.map((arg, index) => (
                <ListRow
                  key={`${arg}-${index}`}
                  label={arg}
                  trailing={
                    <RowTools>
                      <IconButton
                        label={`Remove ${arg}`}
                        onClick={() => setDraft((list) => list.filter((_, idx) => idx !== index))}
                      >
                        <X />
                      </IconButton>
                    </RowTools>
                  }
                />
              ))
            )}
          </RowGroup>
          <div className="grid gap-1.5">
            <div className="flex items-center gap-2">
              <Input
                aria-label="CLI argument"
                aria-invalid={error ? true : undefined}
                placeholder="--flag or value"
                value={adding}
                spellCheck={false}
                onChange={(event) => {
                  setAdding(event.target.value);
                  setError("");
                }}
                onKeyDown={(event) => {
                  if (event.key === "Enter" && !event.nativeEvent.isComposing) {
                    event.preventDefault();
                    add();
                  }
                }}
              />
              <Button disabled={!adding.trim()} onClick={add}>
                Add
              </Button>
            </div>
            <FieldError message={error} />
          </div>
        </DialogBody>
        <DialogFooter>
          <Button variant="quiet" onClick={onClose}>
            Cancel
          </Button>
          <Button variant="primary" disabled={saving} onClick={() => void commit()}>
            Save
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

interface EnvDraftRow {
  key: string;
  name: string;
  mode: EnvEntryMode;
  value: string;
  isSecret: boolean;
  hasStoredSecret: boolean;
}

export function EnvVarsDialog({
  engine,
  entries,
  onSaved,
  onClose,
}: {
  engine: string;
  entries: EnvEntryView[];
  onSaved: (next: CliManageInfo) => void;
  onClose: () => void;
}) {
  const name = engineName(engine);
  const [rows, setRows] = useState<EnvDraftRow[]>(() =>
    entries.map((entry, idx) => ({
      key: `${entry.name}-${idx}`,
      name: entry.name,
      mode: entry.mode,
      value: entry.value ?? "",
      isSecret: entry.isSecret,
      hasStoredSecret: entry.isSecret && entry.hasValue,
    })),
  );
  const [newName, setNewName] = useState("");
  const [newMode, setNewMode] = useState<EnvEntryMode>("set");
  const [newValue, setNewValue] = useState("");
  const [newSecret, setNewSecret] = useState(false);
  const [error, setError] = useState("");
  const [saving, setSaving] = useState(false);

  const addRow = () => {
    const trimmed = newName.trim();
    if (!trimmed) return;
    if (rows.some((row) => row.name === trimmed)) {
      setError(`${trimmed} is already in the list.`);
      return;
    }
    const secret = newSecret || looksSecretName(trimmed);
    setRows((prev) => [
      ...prev,
      {
        key: `${trimmed}-${Date.now()}`,
        name: trimmed,
        mode: newMode,
        value: newMode === "set" ? newValue : "",
        isSecret: secret,
        hasStoredSecret: false,
      },
    ]);
    setNewName("");
    setNewValue("");
    setNewMode("set");
    setNewSecret(false);
    setError("");
  };

  const commit = async () => {
    setSaving(true);
    setError("");
    try {
      const envVars: EnvEntryInput[] = rows.map((row) => {
        const secret = row.isSecret || looksSecretName(row.name);
        if (row.mode === "unset") {
          return { name: row.name, mode: "unset", value: null, isSecret: secret };
        }
        return {
          name: row.name,
          mode: "set",
          value: secret && row.value === "" && row.hasStoredSecret ? null : row.value,
          isSecret: secret,
        };
      });
      const next = await cliManageAPI.saveLaunchConfig(engine, { envVars });
      notifyCliManageChanged();
      notifyCliConfigChanged();
      onSaved(next);
      onClose();
    } catch (reason) {
      setError(errorText(reason));
    } finally {
      setSaving(false);
    }
  };

  const effectiveNewSecret = newSecret || looksSecretName(newName.trim());

  return (
    <Dialog open onOpenChange={(next) => (next ? undefined : onClose())}>
      <DialogContent aria-describedby={undefined} size="lg">
        <DialogHeader>
          <DialogTitle>
            <span className="inline-flex items-center gap-2">
              <AgentLogo agent={engine} name={name} />
              <span>{name} environment variables</span>
            </span>
          </DialogTitle>
        </DialogHeader>
        <DialogBody className="grid max-h-[68vh] gap-3 overflow-y-auto pr-1">
          <Text size="meta" tone="muted" wrap>
            Set variables apply when Misty launches this agent. Unset removes variables inherited
            from your shell. Keys, tokens, and secrets are sealed in the keychain and never logged.
          </Text>
          <RowGroup>
            {rows.length === 0 ? (
              <EmptyState inline line="No environment overrides" />
            ) : (
              rows.map((row, index) => (
                <ListRow
                  key={row.key}
                  label={row.name}
                  description={
                    row.mode === "unset"
                      ? "Unset from shell environment"
                      : row.isSecret
                        ? row.value
                          ? "Will update secret in keychain"
                          : row.hasStoredSecret
                            ? "Sealed in keychain"
                            : "Secret value empty"
                        : row.value || "(empty)"
                  }
                  badge={
                    row.mode === "unset" ? (
                      <Badge tone="amber">Unset</Badge>
                    ) : row.isSecret ? (
                      <Tooltip content="Sealed in keychain">
                        <Badge tone="blue">
                          <KeyRound />
                          Secret
                        </Badge>
                      </Tooltip>
                    ) : undefined
                  }
                  trailing={
                    <RowTools>
                      <IconButton
                        label={`Remove ${row.name}`}
                        onClick={() => setRows((prev) => prev.filter((_, idx) => idx !== index))}
                      >
                        <X />
                      </IconButton>
                    </RowTools>
                  }
                />
              ))
            )}
          </RowGroup>

          <div className="grid gap-2">
            <div className="grid grid-cols-1 gap-2 sm:grid-cols-3">
              <Input
                aria-label="Variable name"
                placeholder="VARIABLE_NAME"
                value={newName}
                spellCheck={false}
                onChange={(event) => {
                  setNewName(event.target.value);
                  setError("");
                }}
              />
              <Select value={newMode} onValueChange={(value) => setNewMode(value as EnvEntryMode)}>
                <SelectTrigger aria-label="Variable action">
                  <SelectValue />
                </SelectTrigger>
                <SelectContent>
                  <SelectItem value="set" label="Set" />
                  <SelectItem value="unset" label="Unset" />
                </SelectContent>
              </Select>
              {newMode === "set" ? (
                <Input
                  aria-label="Variable value"
                  type={effectiveNewSecret ? "password" : "text"}
                  autoComplete="off"
                  placeholder={effectiveNewSecret ? "Secret value" : "Value"}
                  value={newValue}
                  spellCheck={false}
                  onChange={(event) => setNewValue(event.target.value)}
                  onKeyDown={(event) => {
                    if (event.key === "Enter" && !event.nativeEvent.isComposing) {
                      event.preventDefault();
                      addRow();
                    }
                  }}
                />
              ) : (
                <div className="flex items-center">
                  <Text size="meta" tone="muted">
                    Drops shell value
                  </Text>
                </div>
              )}
            </div>
            <div className="flex items-center justify-between gap-2">
              {newMode === "set" ? (
                <div className="flex items-center gap-2">
                  <Switch
                    aria-label="Store in keychain as secret"
                    checked={effectiveNewSecret}
                    disabled={looksSecretName(newName.trim())}
                    onCheckedChange={setNewSecret}
                  />
                  <Text size="meta" tone="muted">
                    Store as secret in keychain
                  </Text>
                </div>
              ) : (
                <span />
              )}
              <Button type="button" disabled={!newName.trim()} onClick={addRow}>
                <Plus />
                Add variable
              </Button>
            </div>
            <FieldError message={error} />
          </div>
        </DialogBody>
        <DialogFooter>
          <Button variant="quiet" onClick={onClose}>
            Cancel
          </Button>
          <Button variant="primary" disabled={saving} onClick={() => void commit()}>
            Save
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
