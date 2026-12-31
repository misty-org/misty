import { type ShortcutCommandDefinition } from "@/shared/shortcuts/shortcutTypes";
import type { ShortcutBindingSet } from "@/native/ipc";
import { Button, IconButton, ShortcutField } from "@misty-ui/desktop";
import { RotateCcw } from "lucide-react";
import { DesktopSettingsRow } from "@/features/settings";
import { settingsDisabledControlClass } from "@/features/settings/settingsConstants";

export interface ShortcutConflict {
  message: string;
  onReassign: () => void;
}

export function ShortcutCommandRow(props: {
  definition: ShortcutCommandDefinition;
  binding: ShortcutBindingSet;
  platform: "macos" | "windows";
  conflict: ShortcutConflict | null;
  disabled: boolean;
  onChange: (value: string | null) => void;
  onRecordingChange: (recording: boolean) => void;
  onRestore: () => void;
}) {
  const { definition, binding } = props;
  const customized = binding.primarySource === "user" || binding.alternateSource === "user";
  return (
    <DesktopSettingsRow label={definition.label} description={definition.description || undefined}>
      <ShortcutField
        label={definition.label}
        className="w-48"
        value={binding.primary}
        platform={props.platform}
        disabled={props.disabled}
        conflict={
          props.conflict ? (
            <span className="flex items-center gap-2">
              {props.conflict.message}
              <Button type="button" variant="quiet" size="sm" onClick={props.conflict.onReassign}>
                Reassign
              </Button>
            </span>
          ) : null
        }
        onRecordingChange={props.onRecordingChange}
        onChange={props.onChange}
      />
      <IconButton
        label={`Restore ${definition.label}`}
        hint="Restore default"
        className={settingsDisabledControlClass}
        disabled={props.disabled || !customized}
        onClick={props.onRestore}
      >
        <RotateCcw />
      </IconButton>
    </DesktopSettingsRow>
  );
}
