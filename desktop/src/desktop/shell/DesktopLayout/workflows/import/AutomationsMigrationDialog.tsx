import { useCallback, useEffect, useRef, useState } from "react";
import { Clock, Upload } from "lucide-react";
import {
  Badge,
  Button,
  Checkbox,
  ChoiceGroup,
  FieldError,
  FileInput,
  MigrationDialog,
  OptionSelect,
  PaneLoading,
  RowGroup,
  RowItem,
  Surface,
  Switch,
  Text,
  notify,
  type MigrationSourceItem,
} from "@misty-ui/desktop";
import {
  closeMigrationModal,
  markMigrationBatchUndone,
  recordMigrationBatch,
  registerMigrationUndoHandler,
  useMigrationModalStore,
} from "@/features/migrations";
import { useRepositoryRegistry } from "@/desktop/shell/DesktopLayout/build-page/repositoryRegistry";
import {
  globalScopeKey,
  useNavigationOwner,
} from "@/desktop/shell/DesktopLayout/navbar/shellModes";
import { invoke } from "@/native/invoke";
import { errorText } from "@/shared/lib/format";
import { hasTauriInternals } from "@/shared/platform/tauri";
import { askBuilder } from "@/desktop/shell/DesktopLayout/workflows/panel/builder";
import { freeWorkflowName } from "@/desktop/shell/DesktopLayout/workflows/workflowActions";
import { editorFor } from "@/desktop/shell/DesktopLayout/workflows/workflowEditor";
import { createWorkflow } from "@/desktop/shell/DesktopLayout/workflows/workflowFiles";
import { askHost } from "@/desktop/shell/DesktopLayout/workflows/workflowHost";
import { useList } from "@/desktop/shell/DesktopLayout/workflows/workflowLists";
import { openPlace } from "@/desktop/shell/DesktopLayout/workflows/workflowPaths";
import {
  buildAiTranslationPrompt,
  buildDraftFromExternalWorkflow,
  buildDraftFromLocalSchedule,
  parseExternalWorkflowText,
  type DiscoveredLocalSchedule,
  type ParsedExternalWorkflow,
  type WebhookReplacementMode,
} from "./externalWorkflowParser";

type AutomationSourceId =
  "n8n" | "zapier" | "make" | "github-actions" | "local-schedules" | "misty";

const AUTOMATION_SOURCES: readonly MigrationSourceItem[] = [
  {
    id: "n8n",
    title: "n8n",
    subtitle: "Import workflow JSON, strip secrets, and replace webhooks with local triggers",
    mark: "n8n",
  },
  {
    id: "zapier",
    title: "Zapier",
    subtitle: "Convert Zapier JSON exports into local Misty drafts",
    mark: "zapier",
  },
  {
    id: "make",
    title: "Make",
    subtitle: "Translate Make (Integromat) blueprint JSON into native Misty blocks",
    mark: "make",
  },
  {
    id: "github-actions",
    title: "GitHub Actions",
    subtitle: "Import .github/workflows/*.yml files as local schedule or agent drafts",
    mark: "github",
  },
  {
    id: "local-schedules",
    title: "Local schedules & cron",
    subtitle: "Read-only scan of crontab, LaunchAgents / systemd timers, and Build repo schedules",
    icon: <Clock aria-hidden="true" />,
  },
  {
    id: "misty",
    title: "Misty workflow JSON",
    subtitle: "Import an exported Misty workflow definition as a local draft",
    mark: "misty",
  },
];

export function AutomationsMigrationDialog() {
  const openSurface = useMigrationModalStore((state) => state.openSurface);
  const initialSourceId = useMigrationModalStore((state) => state.initialSourceId);
  const open = openSurface === "automations";

  const { account, profile, windowId } = useNavigationOwner();
  const scope = globalScopeKey(account, profile, windowId);
  const repositories = useRepositoryRegistry(scope);
  const { items: services } = useList("services");
  const { items: bots } = useList("bots");
  const fileRef = useRef<HTMLInputElement | null>(null);

  const [source, setSource] = useState<AutomationSourceId | null>(null);
  const [parsed, setParsed] = useState<ParsedExternalWorkflow | null>(null);
  const [webhookMode, setWebhookMode] = useState<WebhookReplacementMode>("schedule");
  const [useAiTranslation, setUseAiTranslation] = useState(true);
  const [targetBotId, setTargetBotId] = useState("");
  const [scheduleMode, setScheduleMode] = useState<"bot" | "workflow">("bot");

  const [localSchedules, setLocalSchedules] = useState<DiscoveredLocalSchedule[]>([]);
  const [selectedScheduleIds, setSelectedScheduleIds] = useState<Set<string>>(() => new Set());
  const [scanning, setScanning] = useState(false);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [createdIds, setCreatedIds] = useState<string[]>([]);
  const [lastBatchId, setLastBatchId] = useState<string | null>(null);

  useEffect(() => {
    return registerMigrationUndoHandler("automations", async (batch) => {
      const ids = Array.isArray(batch.meta?.workflowIds)
        ? (batch.meta.workflowIds as string[])
        : [];
      for (const id of ids) {
        await askHost("delete", { id }).catch(() => {});
      }
    });
  }, []);

  const discoverLocalSchedules = useCallback(async () => {
    if (!hasTauriInternals()) return;
    setScanning(true);
    setError(null);
    try {
      const repoPaths = repositories
        .filter((r) => r.executionHostId === "local" && !r.hidden)
        .map((r) => r.path);
      const res = await invoke<{ schedules: DiscoveredLocalSchedule[]; warnings: string[] }>(
        "automation_local_schedules_discover",
        { repoPaths },
      );
      setLocalSchedules(res.schedules);
    } catch (reason) {
      setError(errorText(reason));
    } finally {
      setScanning(false);
    }
  }, [repositories]);

  useEffect(() => {
    if (!open) {
      setSource(null);
      setParsed(null);
      setLocalSchedules([]);
      setSelectedScheduleIds(new Set());
      setError(null);
      setCreatedIds([]);
      setLastBatchId(null);
      return;
    }
    if (
      initialSourceId === "n8n" ||
      initialSourceId === "zapier" ||
      initialSourceId === "make" ||
      initialSourceId === "github-actions" ||
      initialSourceId === "local-schedules" ||
      initialSourceId === "misty"
    ) {
      setSource(initialSourceId);
    }
  }, [initialSourceId, open]);

  useEffect(() => {
    if (open && source === "local-schedules") {
      void discoverLocalSchedules();
    }
  }, [discoverLocalSchedules, open, source]);

  const handleFilePicked = async (file: File | undefined) => {
    if (!file) return;
    setError(null);
    try {
      const text = await file.text();
      setParsed(parseExternalWorkflowText(text));
    } catch (reason) {
      setError(errorText(reason));
      setParsed(null);
    }
  };

  const handleSaveDraft = async () => {
    setSaving(true);
    setError(null);
    const batchId = `auto_${crypto.randomUUID()}`;
    const madeIds: string[] = [];
    try {
      if (source === "local-schedules") {
        const chosen = localSchedules.filter((item) => selectedScheduleIds.has(item.id));
        for (const item of chosen) {
          const draft = buildDraftFromLocalSchedule(item, scheduleMode, targetBotId || undefined);
          const id = await createWorkflow({
            ...draft,
            name: freeWorkflowName(item.name),
          });
          madeIds.push(id);
        }
      } else if (parsed) {
        const draft = buildDraftFromExternalWorkflow(parsed, {
          webhookReplacement: webhookMode,
          targetBotId: targetBotId || undefined,
        });
        const id = await createWorkflow({
          ...draft,
          name: freeWorkflowName(parsed.name),
        });
        madeIds.push(id);

        // Stage 2: optional AI translation using strictly scrubbed Stage 1 representation (never auto-deploys).
        if (useAiTranslation && parsed.format !== "misty" && services?.length) {
          const editor = editorFor(id);
          await editor.reload();
          await askBuilder(
            editor,
            services,
            "",
            buildAiTranslationPrompt(parsed, webhookMode),
          ).catch(() => {});
          await editor.save();
        }
      }

      if (madeIds.length > 0) {
        setCreatedIds(madeIds);
        setLastBatchId(batchId);
        recordMigrationBatch({
          id: batchId,
          surface: "automations",
          source: source ?? "external",
          label: `${madeIds.length} workflow draft${madeIds.length === 1 ? "" : "s"}`,
          itemCount: madeIds.length,
          meta: { workflowIds: madeIds },
        });
        notify({
          message: `Saved ${madeIds.length} draft workflow${madeIds.length === 1 ? "" : "s"} (not deployed).`,
          action: {
            label: "Open",
            onSelect: () => {
              closeMigrationModal();
              openPlace({ view: "workflow", id: madeIds[0] });
            },
          },
        });
      }
    } catch (reason) {
      const msg = errorText(reason);
      setError(msg);
      notify({ tone: "error", message: msg });
    } finally {
      setSaving(false);
    }
  };

  const handleUndo = async () => {
    if (!lastBatchId || createdIds.length === 0) return;
    setSaving(true);
    try {
      for (const id of createdIds) {
        await askHost("delete", { id }).catch(() => {});
      }
      markMigrationBatchUndone(lastBatchId);
      setCreatedIds([]);
      setLastBatchId(null);
      notify({ message: "Imported workflow drafts removed." });
    } finally {
      setSaving(false);
    }
  };

  const botOptions = [
    { value: "", label: "No specific Bot (workflow draft)" },
    ...(bots ?? []).map((b) => ({ value: b.id, label: b.name })),
  ];

  const canConfirm =
    !lastBatchId && (source === "local-schedules" ? selectedScheduleIds.size > 0 : Boolean(parsed));

  return (
    <MigrationDialog
      open={open}
      onOpenChange={(next) => {
        if (!next) closeMigrationModal();
      }}
      size="lg"
      title="Import automations"
      description="Imported workflows are always saved as local drafts and never auto-deployed."
      sources={AUTOMATION_SOURCES}
      selectedSourceId={source}
      onSelectSource={(next) => {
        setSource(next as AutomationSourceId | null);
        setParsed(null);
        setCreatedIds([]);
        setLastBatchId(null);
        setError(null);
      }}
      busy={scanning || saving}
      confirmLabel="Save draft"
      confirmDisabled={!canConfirm}
      hideConfirm={Boolean(lastBatchId)}
      onConfirm={() => void handleSaveDraft()}
      onUndo={lastBatchId ? () => void handleUndo() : undefined}
    >
      <div className="grid gap-3">
        <FileInput
          ref={fileRef}
          accept=".json,.yml,.yaml,application/json,text/yaml"
          onChange={(e) => {
            void handleFilePicked(e.target.files?.[0]);
            e.target.value = "";
          }}
        />

        {source === "local-schedules" ? (
          <div className="grid gap-3">
            <div className="flex items-center justify-between gap-2">
              <ChoiceGroup<"bot" | "workflow">
                label="Draft target"
                size="sm"
                value={scheduleMode}
                onChange={setScheduleMode}
                options={[
                  { value: "bot", label: "Schedule → Bot" },
                  { value: "workflow", label: "Schedule → Workflow" },
                ]}
              />
              {scheduleMode === "bot" ? (
                <OptionSelect
                  aria-label="Target Bot"
                  value={targetBotId}
                  options={botOptions}
                  onValueChange={setTargetBotId}
                />
              ) : null}
            </div>
            {scanning ? (
              <PaneLoading label="Scanning local schedules" inline />
            ) : localSchedules.length === 0 ? (
              <Surface tone="faint" radius="md" className="p-3">
                <Text size="meta" tone="muted">
                  No local cron jobs, LaunchAgents, systemd timers, or scheduled GitHub Actions
                  found.
                </Text>
              </Surface>
            ) : (
              <RowGroup>
                {localSchedules.map((item) => (
                  <RowItem key={item.id} multiline hover="row">
                    <Checkbox
                      checked={selectedScheduleIds.has(item.id)}
                      aria-label={`Select ${item.name}`}
                      onCheckedChange={() =>
                        setSelectedScheduleIds((prev) => {
                          const next = new Set(prev);
                          if (next.has(item.id)) next.delete(item.id);
                          else next.add(item.id);
                          return next;
                        })
                      }
                    />
                    <div className="grid min-w-0 flex-1 gap-0.5">
                      <div className="flex items-center gap-1.5">
                        <Text size="control" weight="medium" tone="bright" className="min-w-0">
                          {item.name}
                        </Text>
                        <Badge>{item.source}</Badge>
                        <Badge>{item.cron}</Badge>
                      </div>
                      <Text size="meta" tone="muted">
                        {item.summary}
                      </Text>
                    </div>
                  </RowItem>
                ))}
              </RowGroup>
            )}
          </div>
        ) : (
          <div className="grid gap-3">
            <div className="flex items-center gap-2">
              <Button variant="secondary" icon={Upload} onClick={() => fileRef.current?.click()}>
                Choose workflow file
              </Button>
              {parsed ? <Badge>{parsed.format}</Badge> : null}
            </div>

            {parsed ? (
              <>
                <Surface tone="faint" radius="md" className="grid gap-1.5 p-3">
                  <Text size="control" weight="medium" tone="bright">
                    {parsed.name}
                  </Text>
                  <Text size="meta" tone="muted">
                    {parsed.steps.length} step{parsed.steps.length === 1 ? "" : "s"} parsed,{" "}
                    {parsed.scrubbedSecretSlots.length} secret slot
                    {parsed.scrubbedSecretSlots.length === 1 ? "" : "s"} scrubbed
                  </Text>
                </Surface>

                {parsed.hasInboundWebhook ? (
                  <Surface tone="faint" radius="md" className="grid gap-2 p-3">
                    <Text size="meta" weight="medium" tone="bright" wrap>
                      Inbound webhook detected — Misty forbids inbound webhooks
                    </Text>
                    {parsed.webhookNotes.map((note) => (
                      <Text key={note} size="caption" tone="muted" wrap>
                        {note}
                      </Text>
                    ))}
                    <ChoiceGroup<WebhookReplacementMode>
                      label="Replace webhook with"
                      size="sm"
                      value={webhookMode}
                      onChange={setWebhookMode}
                      options={[
                        { value: "schedule", label: "Local schedule" },
                        { value: "polling-trigger", label: "Polling trigger" },
                        { value: "manual", label: "Manual start" },
                      ]}
                    />
                  </Surface>
                ) : null}

                {parsed.format !== "misty" ? (
                  <RowGroup>
                    <RowItem multiline>
                      <div className="grid min-w-0 flex-1 gap-0.5">
                        <Text size="control" weight="medium">
                          Translate blocks with workflow builder
                        </Text>
                        <Text size="meta" tone="muted" wrap>
                          Uses only the scrubbed specification (zero keys or tokens) to map steps to
                          native Misty blocks.
                        </Text>
                      </div>
                      <Switch
                        aria-label="Translate blocks with workflow builder"
                        checked={useAiTranslation}
                        onCheckedChange={setUseAiTranslation}
                      />
                    </RowItem>
                  </RowGroup>
                ) : null}

                <div className="grid gap-1.5">
                  <Text size="caption" weight="medium" tone="muted">
                    Needs your setup before deploying
                  </Text>
                  <RowGroup>
                    {parsed.setupChecklist.map((item) => (
                      <RowItem key={`${item.kind}:${item.label}`} multiline>
                        <div className="grid min-w-0 flex-1 gap-0.5">
                          <Text size="control" weight="medium" tone="bright">
                            {item.label}
                          </Text>
                          <Text size="meta" tone="muted" wrap>
                            {item.detail}
                          </Text>
                        </div>
                        <Badge>{item.kind}</Badge>
                      </RowItem>
                    ))}
                  </RowGroup>
                </div>
              </>
            ) : null}
          </div>
        )}

        {error ? <FieldError message={error} /> : null}
        {lastBatchId ? (
          <Surface tone="faint" radius="md" className="p-3">
            <Text size="meta" tone="bright" wrap>
              Saved {createdIds.length} local draft{createdIds.length === 1 ? "" : "s"}. Review the
              setup checklist and deploy when ready.
            </Text>
          </Surface>
        ) : null}
      </div>
    </MigrationDialog>
  );
}
