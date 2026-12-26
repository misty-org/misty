import { AlertTriangle } from "lucide-react";
import {
  BotCard,
  ChoiceGroup,
  Field,
  FieldError,
  Input,
  Surface,
  Switch,
  Text,
  TogglePills,
  type BotCardData,
} from "@misty/ui";
import type { BotPermissionMode } from "@misty/work/bots/bot_card_types";
import type { SpaceTeam } from "@misty/work/tasks/task_types";

const PERMISSION_OPTIONS = [
  { value: "ask" as const, label: "Ask" },
  { value: "approved_ahead" as const, label: "Approved ahead" },
  { value: "bypass" as const, label: "Bypass" },
];

export function BotCardReviewFields({
  cardDisplay,
  existing,
  busy,
  blockedOnPlatform,
  platformReason,
  bypassRisk,
  permissionMode,
  onPermissionModeChange,
  dailyMinutes,
  onDailyMinutesChange,
  dailyDollars,
  onDailyDollarsChange,
  sitesInput,
  onSitesInputChange,
  foldersInput,
  foldersError,
  onFoldersInputChange,
  teams,
  teamIds,
  onTeamIdsChange,
  openWebEnabled,
  onOpenWebChange,
  commandLineEnabled,
  onCommandLineChange,
  formError,
  onCancel,
  onEdit,
  onConfirm,
}: {
  cardDisplay: BotCardData;
  existing: boolean;
  busy: boolean;
  blockedOnPlatform: boolean;
  platformReason?: string;
  bypassRisk: boolean;
  permissionMode: BotPermissionMode;
  onPermissionModeChange: (mode: BotPermissionMode) => void;
  dailyMinutes: string;
  onDailyMinutesChange: (value: string) => void;
  dailyDollars: string;
  onDailyDollarsChange: (value: string) => void;
  sitesInput: string;
  onSitesInputChange: (value: string) => void;
  foldersInput: string;
  foldersError?: string;
  onFoldersInputChange: (value: string) => void;
  /** The teams of the Space it works in. */
  teams: readonly SpaceTeam[];
  teamIds: readonly string[];
  onTeamIdsChange: (ids: string[]) => void;
  openWebEnabled: boolean;
  onOpenWebChange: (checked: boolean) => void;
  commandLineEnabled: boolean;
  onCommandLineChange: (checked: boolean) => void;
  formError: string | null;
  onCancel: () => void;
  onEdit: () => void;
  onConfirm: () => void;
}) {
  // One that is on the card but not in the Space any more stays there to be taken off.
  const teamChoices = [
    ...teams.map((team) => ({ value: team.id, label: team.name })),
    ...teamIds
      .filter((id) => !teams.some((team) => team.id === id))
      .map((id) => ({ value: id, label: id })),
  ];
  return (
    <>
      <BotCard
        {...cardDisplay}
        busy={busy}
        onCancel={onCancel}
        onEdit={onEdit}
        onConfirm={blockedOnPlatform ? undefined : onConfirm}
        confirmLabel={existing ? "Re-sign" : "Confirm"}
      />

      <Field label="Permission mode">
        <ChoiceGroup<BotPermissionMode>
          label="Permission mode"
          value={permissionMode}
          options={PERMISSION_OPTIONS}
          disabled={busy}
          onChange={onPermissionModeChange}
        />
      </Field>

      {bypassRisk ? (
        <Surface
          tone="card"
          edge="hairline"
          state="waiting"
          radius="lg"
          data-testid="bypass-risk-warning"
          className="flex items-start gap-2.5 p-3"
        >
          <AlertTriangle aria-hidden="true" />
          <Text size="meta" tone="waiting" wrap>
            Bypass runs local commands without asking while internet access is enabled. Untrusted
            pages could influence commands.
          </Text>
        </Surface>
      ) : null}

      <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
        <Field label="Daily working minutes">
          <Input
            inputMode="numeric"
            value={dailyMinutes}
            disabled={busy}
            onChange={(e) => onDailyMinutesChange(e.target.value)}
          />
        </Field>
        <Field label="Daily dollar limit (optional)">
          <Input
            inputMode="decimal"
            placeholder="No dollar cap"
            value={dailyDollars}
            disabled={busy}
            onChange={(e) => onDailyDollarsChange(e.target.value)}
          />
        </Field>
      </div>

      <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
        <Field label="My sites (comma-separated)">
          <Input
            placeholder="github.com, linear.app"
            value={sitesInput}
            disabled={busy}
            onChange={(e) => onSitesInputChange(e.target.value)}
          />
        </Field>
        <Field label="Folders it may code in (comma-separated)" error={foldersError}>
          <Input
            placeholder="/Users/you/code/shop"
            value={foldersInput}
            disabled={busy}
            onChange={(e) => onFoldersInputChange(e.target.value)}
          />
        </Field>
      </div>

      {teamChoices.length ? (
        <Field label="Teams" hint="Pick none to let it work with every team of its Space.">
          <TogglePills
            label="Teams"
            options={teamChoices}
            selected={teamIds}
            onToggle={(id, on) =>
              onTeamIdsChange(on ? [...teamIds, id] : teamIds.filter((other) => other !== id))
            }
          />
        </Field>
      ) : null}

      <div className="flex items-center justify-between gap-4">
        <Text size="meta">Open web research (signed out)</Text>
        <Switch
          aria-label="Open web research"
          checked={openWebEnabled}
          disabled={busy}
          onCheckedChange={onOpenWebChange}
        />
      </div>

      <div className="flex items-center justify-between gap-4">
        <Text size="meta">Command line in lock</Text>
        <Switch
          aria-label="Command line in lock"
          checked={commandLineEnabled}
          disabled={busy}
          onCheckedChange={onCommandLineChange}
        />
      </div>

      {blockedOnPlatform ? (
        <Surface
          tone="card"
          edge="hairline"
          state="waiting"
          radius="lg"
          data-testid="biometric-platform-note"
          className="p-3"
        >
          <Text size="meta" tone="waiting" wrap>
            {platformReason ||
              "Raising Bot powers isn't available on this computer. Sign from a Mac or phone with Touch ID or Face ID, or lower powers here."}
          </Text>
        </Surface>
      ) : null}

      {formError ? <FieldError message={formError} /> : null}
    </>
  );
}
