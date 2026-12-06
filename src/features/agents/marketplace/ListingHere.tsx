import { useState } from "react";

import { skillsHubAPI, type SkillTargetId } from "@/features/engine-config/skills";

import { registryInstalls } from "@/native/registry";

import {
  Button,
  Field,
  Input,
  Mark,
  notify,
  SettingsRow,
  SettingsSection,
  StoreSheetSection,
  Switch,
  useConfirmDelete,
} from "@misty/ui";
import type { ListingEntry, McpEntry, PluginEntry } from "@/native/registry";
import {
  addPackage,
  disconnectRemote,
  removePackage,
  runsHere,
  useMcpHere,
  useReadyEngines,
  useInstallRecords,
  useSkillsHere,
} from "./explore_installs";

import { failureText } from "./explore_index";
import type { ListingItem } from "./explore_view";

export function ListingHere({ item }: { item: ListingItem }) {
  if (item.kind === "skills") return <SkillHere entry={item.entry} />;
  if (item.kind === "plugins") return <PluginHere entry={item.entry} />;
  return <McpHere entry={item.entry} />;
}

export function useListingUninstall(item: ListingItem) {
  const skills = useSkillsHere();
  const records = useInstallRecords();
  const mcp = useMcpHere();
  const engines = useReadyEngines();
  const { confirm, dialog } = useConfirmDelete();
  const { entry } = item;
  const ask = (onConfirm: () => Promise<void>, keys = false) =>
    void confirm({
      title: `Uninstall ${entry.name}?`,
      what: `${entry.name} leaves every engine on this computer${keys ? ", with any keys it was given" : ""}. You can get it again here.`,
      confirmLabel: "Uninstall",
      onConfirm,
    });
  let onSelect: (() => void) | null = null;
  if (item.kind === "skills") {
    const row = skills.of(item.entry);
    if (row)
      onSelect = () =>
        ask(async () => {
          await skillsHubAPI.uninstall(row.id);
          await skills.reload();
        });
  } else if (item.kind === "plugins") {
    const placed = records.data?.some((one) => one.kind === "plugins" && one.id === entry.id);
    if (placed)
      onSelect = () =>
        ask(async () => {
          await registryInstalls.removePlugin(entry.id);
          await records.reload();
        });
  } else {
    const here = mcp.of(item.entry);
    const removable = [
      ...new Set(
        here.configured
          .filter((one) => engines.some((engine) => engine.id === one.engine && engine.mcp))
          .map((one) => one.engine),
      ),
    ];
    if (!here.connection && removable.length)
      onSelect = () =>
        ask(async () => {
          await removePackage(item.entry, removable);
          mcp.reload();
        }, true);
  }
  return { uninstall: onSelect ? { onSelect } : undefined, dialog };
}

function SkillHere({ entry }: { entry: ListingEntry }) {
  const skills = useSkillsHere();
  const engines = useReadyEngines().filter((engine) => engine.skills);
  const row = skills.of(entry);
  if (!row) return null;
  const setTargets = async (targets: SkillTargetId[]) => {
    try {
      await skillsHubAPI.setTargets(row.id, targets);
      await skills.reload();
    } catch (reason) {
      notify({ message: failureText(reason, `${entry.name} couldn't be changed.`), tone: "error" });
    }
  };
  return engines.length ? (
    <SettingsSection title="On your engines">
      {engines.map((engine) => {
        const target = engine.skills as SkillTargetId;
        const on = row.targets.includes(target);
        return (
          <SettingsRow
            key={engine.id}
            label={engine.name}
            leading={<Mark of={`engine:${engine.id}`} label={engine.name} size={18} />}
          >
            <Switch
              checked={on}
              aria-label={`${entry.name} in ${engine.name}`}
              onCheckedChange={(next) =>
                void setTargets(
                  next ? [...row.targets, target] : row.targets.filter((one) => one !== target),
                )
              }
            />
          </SettingsRow>
        );
      })}
    </SettingsSection>
  ) : null;
}

function PluginHere({ entry }: { entry: PluginEntry }) {
  const records = useInstallRecords();
  const engines = useReadyEngines();
  const record = records.data?.find((one) => one.kind === "plugins" && one.id === entry.id);
  if (!record) return null;
  const nameOf = (id: string) =>
    engines.find((engine) => engine.id === id || engine.skills === id)?.name ?? id;
  return record.placed.length ? (
    <SettingsSection title="On your engines">
      {record.placed.map((one) => (
        <SettingsRow
          key={`${one.engine}:${one.how}`}
          label={nameOf(one.engine)}
          leading={<Mark of={`engine:${one.engine}`} label={nameOf(one.engine)} size={18} />}
          description={
            one.how === "plugin"
              ? one.parts?.length
                ? `Its ${listParts(one.parts)}, as the engine's own plugin`
                : "Installed as the engine's own plugin"
              : one.skills.length === 1
                ? "Its skill, in the engine's skills"
                : `Its ${one.skills.length} skills, in the engine's skills`
          }
        />
      ))}
    </SettingsSection>
  ) : null;
}

const partNames: Record<string, string> = {
  skills: "skills",
  commands: "commands",
  agents: "agents",
  hooks: "hooks",
  mcp: "MCP servers",
  apps: "apps",
  rules: "rules",
  lsp: "language servers",
};

function listParts(parts: string[]) {
  const names = parts.map((part) => partNames[part] ?? part);
  return names.length > 1
    ? `${names.slice(0, -1).join(", ")} and ${names[names.length - 1]}`
    : names[0];
}

function McpHere({ entry }: { entry: McpEntry }) {
  const mcp = useMcpHere();
  const engines = useReadyEngines().filter((engine) => engine.mcp);
  const here = mcp.of(entry);
  if (here.connection)
    return (
      <SettingsSection title="Account">
        <SettingsRow
          label={`Signed in to ${entry.maker}`}
          description="As you, on this computer only"
        >
          <Button
            variant="quiet"
            size="sm"
            onClick={() =>
              void disconnectRemote(here.connection?.id ?? "").then(mcp.reload, (reason: unknown) =>
                notify({
                  message: failureText(reason, `${entry.name} couldn't be signed out.`),
                  tone: "error",
                }),
              )
            }
          >
            Sign out
          </Button>
        </SettingsRow>
      </SettingsSection>
    );
  if (here.configured.length)
    return (
      <SettingsSection title="On your engines">
        {here.configured.map((one) => {
          const engine = engines.find((each) => each.id === one.engine);
          return (
            <SettingsRow
              key={one.id}
              label={engine?.name ?? one.engine}
              leading={
                <Mark of={`engine:${one.engine}`} label={engine?.name ?? one.engine} size={18} />
              }
            >
              <Switch
                checked={one.enabled}
                disabled={!one.writable}
                aria-label={`${entry.name} in ${engine?.name ?? one.engine}`}
                onCheckedChange={(next) =>
                  void mcp.setEnabled(one, next).catch((reason: unknown) =>
                    notify({
                      message: failureText(reason, `${entry.name} couldn't be changed.`),
                      tone: "error",
                    }),
                  )
                }
              />
            </SettingsRow>
          );
        })}
      </SettingsSection>
    );
  if (entry.remote || !runsHere(entry) || !entry.env?.length) return null;
  return (
    <McpSetUp entry={entry} engines={engines.map((engine) => engine.id)} onAdded={mcp.reload} />
  );
}

function McpSetUp({
  entry,
  engines,
  onAdded,
}: {
  entry: McpEntry;
  engines: string[];
  onAdded: () => void;
}) {
  const [values, setValues] = useState<Record<string, string>>({});
  const [busy, setBusy] = useState(false);
  const env = entry.env ?? [];
  const ready = env.every((one) => !one.required || values[one.name]?.trim());
  const add = async () => {
    setBusy(true);
    try {
      await addPackage(
        entry,
        engines,
        env.flatMap((one) =>
          values[one.name]?.trim() ? [[one.name, values[one.name].trim()] as [string, string]] : [],
        ),
      );
      onAdded();
    } catch (reason) {
      notify({ message: failureText(reason, `${entry.name} couldn't be added.`), tone: "error" });
    } finally {
      setBusy(false);
    }
  };
  return (
    <StoreSheetSection title={`Set up ${entry.name}`}>
      <div className="grid gap-4">
        {env.map((one) => (
          <Field key={one.name} label={one.required ? one.name : `${one.name} (optional)`}>
            <Input
              type={one.secret ? "password" : "text"}
              autoComplete="off"
              value={values[one.name] ?? ""}
              onChange={(event) =>
                setValues((current) => ({ ...current, [one.name]: event.target.value }))
              }
            />
          </Field>
        ))}
        <div>
          <Button
            variant="get"
            disabled={busy || !ready || !engines.length}
            onClick={() => void add()}
          >
            {engines.length === 1 ? "Add to your engine" : "Add to your engines"}
          </Button>
        </div>
      </div>
    </StoreSheetSection>
  );
}
