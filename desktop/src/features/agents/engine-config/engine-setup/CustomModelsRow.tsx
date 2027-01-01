import { useState } from "react";
import { X } from "lucide-react";
import {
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
} from "@misty-ui/desktop";
import { DesktopSettingsRow } from "@features/settings";
import { notifyCliConfigChanged } from "@features/agents/engine-config/channels/providers";
import { engineName, type ConfigurableEngineId } from "@features/agents/engine-config/channels/engines";
import type { EngineSettings, SaveEngineSettings } from "./api";

function CustomModelsDialog({
  engine,
  models,
  save,
  onClose,
}: {
  engine: ConfigurableEngineId;
  models: string[];
  save: SaveEngineSettings;
  onClose: () => void;
}) {
  const [draft, setDraft] = useState(models);
  const [adding, setAdding] = useState("");
  const [error, setError] = useState("");
  const [saving, setSaving] = useState(false);
  const add = () => {
    const id = adding.trim();
    if (!id) return;
    if (draft.includes(id)) {
      setError("That model is already in the list.");
      return;
    }
    setError("");
    setDraft((list) => [...list, id]);
    setAdding("");
  };
  const commit = async () => {
    setSaving(true);
    const failed = await save((latest) => ({
      ...latest,
      customModels: { ...latest.customModels, [engine]: draft },
    }));
    setSaving(false);
    if (failed) {
      setError(failed);
      return;
    }
    notifyCliConfigChanged();
    onClose();
  };
  return (
    <Dialog open onOpenChange={(next) => (next ? undefined : onClose())}>
      <DialogContent aria-describedby={undefined} size="md">
        <DialogHeader>
          <DialogTitle>{engineName(engine)} custom models</DialogTitle>
        </DialogHeader>
        <DialogBody className="grid gap-3">
          <RowGroup>
            {draft.length === 0 ? (
              <EmptyState inline line="No custom models" />
            ) : (
              draft.map((model) => (
                <ListRow
                  key={model}
                  label={model}
                  trailing={
                    <RowTools>
                      <IconButton
                        label={`Remove ${model}`}
                        onClick={() => setDraft((list) => list.filter((item) => item !== model))}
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
                aria-label="Model name"
                aria-invalid={error ? true : undefined}
                placeholder="Model name"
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

export function CustomModelsRow({
  engine,
  settings,
  save,
}: {
  engine: ConfigurableEngineId;
  settings: EngineSettings;
  save: SaveEngineSettings;
}) {
  const [open, setOpen] = useState(false);
  const models = settings.customModels?.[engine] ?? [];
  return (
    <DesktopSettingsRow label="Custom models">
      {models.length ? <Badge variant="secondary">{models.length}</Badge> : null}
      <Button onClick={() => setOpen(true)}>Edit</Button>
      {open ? (
        <CustomModelsDialog
          engine={engine}
          models={models}
          save={save}
          onClose={() => setOpen(false)}
        />
      ) : null}
    </DesktopSettingsRow>
  );
}
