import { Lock, MousePointerClick, Volume2, type LucideIcon } from "lucide-react";
import { Mark, OptionSelect, Surface, Switch, Text, type BuddyMode } from "@misty/ui";
import type { BuddyConfigPatch, BuddySnapshot } from "./buddy_controls";
import { BuddyIconLabel } from "./BuddyFold";

function QuickSwitch({
  icon,
  label,
  checked,
  onCheckedChange,
}: {
  icon: LucideIcon;
  label: string;
  checked: boolean;
  onCheckedChange: (checked: boolean) => void;
}) {
  return (
    <label className="flex min-h-6 cursor-pointer items-center justify-between gap-3">
      <BuddyIconLabel icon={icon}>{label}</BuddyIconLabel>
      <Switch aria-label={label} checked={checked} onCheckedChange={onCheckedChange} />
    </label>
  );
}

/** Buddy's mode, engine and switches, as its popover shows them. */
export function BuddyQuickSettings({
  state,
  onConfigure,
}: {
  state: Pick<
    BuddySnapshot,
    "mode" | "engineId" | "availableEngines" | "driveConsent" | "privateMode" | "speakReplies"
  >;
  onConfigure: (patch: BuddyConfigPatch) => void;
}) {
  return (
    <>
      <div className="grid grid-cols-2 gap-2.5">
        <div className="flex min-w-0 flex-col gap-1">
          <Text bare size="caption" weight="medium" tone="muted">
            Mode
          </Text>
          <OptionSelect
            aria-label="Buddy control mode"
            value={state.mode}
            onValueChange={(mode) => onConfigure({ mode: mode as BuddyMode })}
            options={[
              { value: "background", label: "Background" },
              { value: "dry_run", label: "Dry-run" },
              { value: "guide", label: "Guide" },
              {
                value: "drive",
                label: state.driveConsent ? "Drive" : "Drive (locked)",
                disabled: !state.driveConsent,
                reason: state.driveConsent ? undefined : "Enable Allow Drive mode below first.",
              },
            ]}
          />
        </div>
        <div className="flex min-w-0 flex-col gap-1">
          <Text bare size="caption" weight="medium" tone="muted">
            Engine
          </Text>
          <OptionSelect
            aria-label="Buddy CLI engine"
            value={state.engineId}
            onValueChange={(engineId) => onConfigure({ engineId })}
            options={
              state.availableEngines.length > 0
                ? state.availableEngines.map((engine) => ({
                    value: engine.id,
                    icon: <Mark of={`engine:${engine.id}`} label={engine.name} aria-hidden />,
                    label: engine.installed ? engine.name : `${engine.name} (not installed)`,
                    disabled: !engine.installed,
                    reason: engine.installed ? undefined : `Install ${engine.name} to use it here.`,
                  }))
                : [
                    {
                      value: state.engineId,
                      icon: <Mark of={`engine:${state.engineId}`} aria-hidden />,
                      label: state.engineId,
                    },
                  ]
            }
          />
        </div>
      </div>

      <Surface
        tone="workspace"
        edge="hairline"
        radius="lg"
        className="flex flex-col gap-2.5 px-3 py-2.5"
      >
        <QuickSwitch
          icon={MousePointerClick}
          label="Allow Drive mode"
          checked={state.driveConsent}
          onCheckedChange={(driveConsent) => onConfigure({ driveConsent })}
        />
        <QuickSwitch
          icon={Lock}
          label="Private mode"
          checked={state.privateMode}
          onCheckedChange={(privateMode) => onConfigure({ privateMode })}
        />
        <QuickSwitch
          icon={Volume2}
          label="Speak replies"
          checked={state.speakReplies}
          onCheckedChange={(speakReplies) => onConfigure({ speakReplies })}
        />
      </Surface>
    </>
  );
}
