import { Plus } from "lucide-react";
import { useState, type DragEvent } from "react";
import {
  DesktopSettingsNotice,
  DesktopSettingsRow,
  DesktopSettingsSection,
} from "@features/settings";
import {
  AgentLogo,
  AlertDialog,
  AlertDialogAction,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
  Button,
  PaneLoading,
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
  Switch,
  Text,
  type SectionHeadingAction,
} from "@misty-ui/desktop";
import { EngineSetupSections } from "@features/agents/engine-config/engine-setup/EngineSetupSections";
import { geminiMinimum, geminiSignIn } from "@features/agents/engine-config/gemini";
import { AccountProfilesSection } from "./AccountProfilesSection";
import { channelsAPI } from "./api";
import { ChannelRow } from "./ChannelRow";
import {
  EXTRA_PROVIDER_ENGINES,
  OFFERED_ENGINES,
  OFFICIAL_EDITABLE_ENGINES,
  engineName,
  supportsAccountProfiles,
  type ConfigurableEngineId,
  type EngineId,
} from "./engines";
import { OfficialEditDialog } from "./OfficialEditDialog";
import { ProviderDialog, type ProviderFormValue } from "./ProviderDialog";
import {
  PSEUDO_LOCAL,
  claudeSettingsJson,
  codexAuthJson,
  codexConfigToml,
  type ProviderEntry,
} from "./providers";
import { useCliConfig, type CliConfigState } from "./useCliConfig";

function formValueOf(entry: ProviderEntry): ProviderFormValue {
  return {
    name: entry.name,
    remark: entry.remark,
    baseUrl: entry.baseUrl,
    apiKey: "",
    model: entry.model,
    settingsJson: claudeSettingsJson(entry.raw),
    configToml: codexConfigToml(entry.raw),
    authJson: codexAuthJson(entry.raw),
  };
}

const PICKER_ENGINES: readonly ConfigurableEngineId[] = [
  ...OFFERED_ENGINES,
  ...EXTRA_PROVIDER_ENGINES,
];

export function EnginePicker({
  engine,
  onChange,
}: {
  engine: ConfigurableEngineId;
  onChange: (engine: ConfigurableEngineId) => void;
}) {
  return (
    <Select value={engine} onValueChange={onChange}>
      <SelectTrigger className="w-56" aria-label="Engine">
        <SelectValue />
      </SelectTrigger>
      <SelectContent>
        {PICKER_ENGINES.map((id) => {
          const label = engineName(id);
          return (
            <SelectItem
              key={id}
              value={id}
              icon={<AgentLogo agent={id} name={label} size={14} />}
              label={label}
            />
          );
        })}
      </SelectContent>
    </Select>
  );
}

function useDragOrder(cli: CliConfigState) {
  const [dragging, setDragging] = useState<string | null>(null);
  return (id: string) => ({
    dragging: dragging === id,
    onDragStart: (event: DragEvent) => {
      event.dataTransfer.effectAllowed = "move";
      setDragging(id);
    },
    onDragOver: (event: DragEvent) => {
      if (dragging && dragging !== id) event.preventDefault();
    },
    onDrop: (event: DragEvent) => {
      event.preventDefault();
      const from = dragging;
      setDragging(null);
      if (!from || from === id) return;
      const ids = cli.entries.map((entry) => entry.id).filter((existing) => existing !== from);
      ids.splice(ids.indexOf(id), 0, from);
      void cli.mutate(() => channelsAPI.reorder(cli.engine, ids));
    },
  });
}

function channelsAction(cli: CliConfigState): SectionHeadingAction | undefined {
  if (!cli.sections || !cli.enabled || cli.engine === "gemini") return undefined;
  const base = { label: "Add channel", icon: Plus, showLabel: true, disabled: cli.busy };
  return { ...base, onSelect: () => cli.setDialog({}) };
}

function ChannelsRows({ cli }: { cli: CliConfigState }) {
  const { engine, busy, enabled, entries, currentId } = cli;
  const dragFor = useDragOrder(cli);
  const name = engineName(engine);
  const officialEditable = (OFFICIAL_EDITABLE_ENGINES as readonly string[]).includes(engine);
  return (
    <>
      <DesktopSettingsRow
        label={`Use ${name}`}
        description="While it's off, this engine is hidden from pickers and can't start new chats."
      >
        <Switch
          aria-label={`Use ${name}`}
          checked={enabled}
          disabled={busy}
          onCheckedChange={(on) => void cli.mutate(() => channelsAPI.setEnabled(engine, on))}
        />
      </DesktopSettingsRow>
      {enabled && engine === "gemini" ? (
        <DesktopSettingsRow
          label={`${name}’s own config`}
          leading={<AgentLogo agent="gemini" name={name} />}
          description={`Use Gemini CLI ${geminiMinimum} or newer. ${geminiSignIn}`}
        >
          <Text size="meta" tone="muted">
            Supervised sessions
          </Text>
        </DesktopSettingsRow>
      ) : enabled ? (
        <>
          <DesktopSettingsRow
            label={`${name}'s own config`}
            description="Its own sign-in and config files"
            leading={<AgentLogo agent={engine} name={name} />}
          >
            {officialEditable ? (
              <Button type="button" disabled={busy} onClick={() => cli.setOfficialEditing(true)}>
                Edit
              </Button>
            ) : null}
            <Switch
              aria-label={`${name}'s own config`}
              checked={cli.officialActive}
              disabled={busy || cli.officialActive}
              onCheckedChange={(on) => {
                if (on) cli.activate(PSEUDO_LOCAL);
              }}
            />
          </DesktopSettingsRow>
          {entries.map((entry) => (
            <ChannelRow
              key={entry.id}
              entry={entry}
              current={currentId === entry.id}
              busy={busy}
              drag={dragFor(entry.id)}
              onToggle={(on) => cli.activate(on ? entry.id : PSEUDO_LOCAL)}
              onEdit={() => cli.setDialog({ entry })}
              onDelete={() => cli.setPendingDelete(entry)}
            />
          ))}
        </>
      ) : null}
    </>
  );
}

export function ChannelsSection() {
  const [engine, setEngine] = useState<ConfigurableEngineId>("claude" satisfies EngineId);
  const cli = useCliConfig(engine);
  const editing = cli.dialog?.entry;
  return (
    <>
      {cli.error ? <DesktopSettingsNotice>{cli.error}</DesktopSettingsNotice> : null}
      <DesktopSettingsSection
        title="Channels"
        section="engines-channels"
        action={channelsAction(cli)}
      >
        <DesktopSettingsRow label="Engine">
          <EnginePicker engine={engine} onChange={setEngine} />
        </DesktopSettingsRow>
        {cli.sections ? (
          <ChannelsRows cli={cli} />
        ) : cli.error ? null : (
          <PaneLoading label="Reading channels" inline />
        )}
      </DesktopSettingsSection>
      {cli.sections && cli.enabled && supportsAccountProfiles(engine) ? (
        <AccountProfilesSection key={`profiles:${engine}`} engine={engine} />
      ) : null}
      {cli.sections && cli.enabled && engine !== "gemini" ? (
        <EngineSetupSections engine={engine} />
      ) : null}

      {cli.dialog && engine !== "gemini" ? (
        <ProviderDialog
          key={editing?.id ?? "new"}
          engine={engine}
          title={editing ? "Edit channel" : `Add a ${engineName(engine)} channel`}
          initial={editing ? formValueOf(editing) : undefined}
          channelId={editing?.id}
          hasKey={editing?.hasKey ?? false}
          onSubmit={cli.saveProvider}
          onCancel={() => cli.setDialog(null)}
        />
      ) : null}
      {engine !== "gemini" && <OfficialEditDialog cli={cli} />}
      <AlertDialog
        open={cli.pendingDelete != null}
        onOpenChange={(open) => (open ? undefined : cli.setPendingDelete(null))}
      >
        <AlertDialogContent>
          <AlertDialogHeader>
            <AlertDialogTitle>Delete “{cli.pendingDelete?.name}”?</AlertDialogTitle>
          </AlertDialogHeader>
          <AlertDialogFooter>
            <AlertDialogCancel>Cancel</AlertDialogCancel>
            <AlertDialogAction onClick={cli.confirmDelete}>Delete</AlertDialogAction>
          </AlertDialogFooter>
        </AlertDialogContent>
      </AlertDialog>
    </>
  );
}
