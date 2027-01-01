import { useState } from "react";
import { Badge, Button } from "@misty-ui/desktop";
import { DesktopSettingsRow } from "@features/settings";
import {
  engineName,
  type ConfigurableEngineId,
} from "@features/agents/engine-config/channels/engines";
import type { EngineSettings, SaveEngineSettings } from "./api";
import { StringListDialog } from "./StringListDialog";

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
        <StringListDialog
          title={`${engineName(engine)} custom models`}
          entries={models}
          empty="No custom models"
          inputLabel="Model name"
          placeholder="Model name"
          refuse={(model, list) =>
            list.includes(model) ? "That model is already in the list." : undefined
          }
          save={async (customModels) => {
            const failed = await save((latest) => ({
              ...latest,
              customModels: { ...latest.customModels, [engine]: customModels },
            }));
            if (failed) throw new Error(failed);
          }}
          onClose={() => setOpen(false)}
        />
      ) : null}
    </DesktopSettingsRow>
  );
}
