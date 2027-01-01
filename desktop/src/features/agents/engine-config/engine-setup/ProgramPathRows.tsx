import { useState, type ReactNode } from "react";
import {
  Button,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  FieldError,
  Input,
  Text,
} from "@misty-ui/desktop";
import { DesktopSettingsRow } from "@features/settings";
import { notifyCliConfigChanged } from "@features/agents/engine-config/channels/providers";
import {
  engineName,
  type ConfigurableEngineId,
} from "@features/agents/engine-config/channels/engines";
import { notifyCliManageChanged } from "@api/native/cliManage";
import { pickPaths } from "@shared/lib/filePick";
import { binKey, type EngineSettings, type SaveEngineSettings } from "./api";

function stringOf(value: unknown): string | null {
  return typeof value === "string" && value.trim() ? value : null;
}

/** A program's path or version at the end of its row. */
export function PathText({ children }: { children: ReactNode }) {
  return (
    <Text full size="meta" tone="muted" className="min-w-0 max-w-65">
      {children}
    </Text>
  );
}

function PathDialog({
  title,
  current,
  directory,
  onSave,
  onClose,
}: {
  title: string;
  current: string | null;
  directory: boolean;
  onSave: (value: string | null) => Promise<string | null>;
  onClose: () => void;
}) {
  const [draft, setDraft] = useState(current ?? "");
  const [error, setError] = useState("");
  const [saving, setSaving] = useState(false);
  const commit = async (value: string | null) => {
    setSaving(true);
    const failed = await onSave(value);
    setSaving(false);
    if (failed) setError(failed);
    else onClose();
  };
  const choose = async () => {
    const [picked] = await pickPaths({ folders: directory, title });
    if (picked) setDraft(picked);
  };
  return (
    <Dialog open onOpenChange={(next) => (next ? undefined : onClose())}>
      <DialogContent aria-describedby={undefined} size="md">
        <DialogHeader>
          <DialogTitle>{title}</DialogTitle>
        </DialogHeader>
        <DialogBody className="grid gap-2">
          <div className="flex items-center gap-2">
            <Input
              aria-label={title}
              aria-invalid={error ? true : undefined}
              placeholder={directory ? "Default folder" : "Found on PATH"}
              value={draft}
              spellCheck={false}
              onChange={(event) => {
                setDraft(event.target.value);
                setError("");
              }}
            />
            <Button onClick={() => void choose()}>Choose</Button>
          </div>
          <FieldError message={error} />
        </DialogBody>
        <DialogFooter
          start={
            current ? (
              <Button variant="quiet" disabled={saving} onClick={() => void commit(null)}>
                Clear
              </Button>
            ) : null
          }
        >
          <Button variant="quiet" onClick={onClose}>
            Cancel
          </Button>
          <Button
            variant="primary"
            disabled={saving || !draft.trim() || draft.trim() === (current ?? "")}
            onClick={() => void commit(draft.trim())}
          >
            Save
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

export function ProgramPathRow({
  engine,
  settings,
  save,
}: {
  engine: ConfigurableEngineId;
  settings: EngineSettings;
  save: SaveEngineSettings;
}) {
  const [open, setOpen] = useState(false);
  const key = binKey(engine);
  const current = stringOf(settings.binOverrides?.[key]);
  const title = `${engineName(engine)} program`;
  return (
    <DesktopSettingsRow label="Program path">
      <PathText>{current ?? "Found on PATH"}</PathText>
      <Button onClick={() => setOpen(true)}>{current ? "Change" : "Set"}</Button>
      {open ? (
        <PathDialog
          title={title}
          current={current}
          directory={false}
          onClose={() => setOpen(false)}
          onSave={(value) =>
            save((latest) => {
              const binOverrides = { ...latest.binOverrides };
              if (value) binOverrides[key] = value;
              else delete binOverrides[key];
              return { ...latest, binOverrides };
            }).then((failed) => {
              if (!failed) {
                notifyCliConfigChanged();
                notifyCliManageChanged();
              }
              return failed;
            })
          }
        />
      ) : null}
    </DesktopSettingsRow>
  );
}

export function CodexHomeRow({
  settings,
  save,
}: {
  settings: EngineSettings;
  save: SaveEngineSettings;
}) {
  const [open, setOpen] = useState(false);
  const current = stringOf(settings.codexHome);
  return (
    <DesktopSettingsRow label="Codex home">
      <PathText>{current ?? "~/.codex"}</PathText>
      <Button onClick={() => setOpen(true)}>{current ? "Change" : "Set"}</Button>
      {open ? (
        <PathDialog
          title="Codex home"
          current={current}
          directory
          onClose={() => setOpen(false)}
          onSave={(value) =>
            save((latest) => ({ ...latest, codexHome: value })).then((failed) => {
              if (!failed) notifyCliConfigChanged();
              return failed;
            })
          }
        />
      ) : null}
    </DesktopSettingsRow>
  );
}
