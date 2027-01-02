import { useEffect, useRef, useState } from "react";
import { Upload } from "lucide-react";
import {
  Badge,
  Button,
  Checkbox,
  FieldError,
  FileInput,
  MigrationDialog,
  PaneLoading,
  RowGroup,
  RowItem,
  Surface,
  Text,
  notify,
  type MigrationSourceItem,
} from "@misty-ui/desktop";
import { apiRequest } from "@api/client/request";
import {
  closeMigrationModal,
  markMigrationBatchUndone,
  recordMigrationBatch,
  registerMigrationUndoHandler,
  useMigrationModalStore,
} from "@features/account/migrations";
import { spaceNavigationName, useWindowSpace } from "@features/spaces";
import { errorText } from "@shared/lib/format";
import {
  parseDiscordExport,
  parseSlackZipExport,
  type ParsedSocialExport,
} from "./socialMigrationParser";

type SocialSourceId = "slack" | "discord";

const SOCIAL_SOURCES: readonly MigrationSourceItem[] = [
  {
    id: "slack",
    title: "Slack workspace export (.zip)",
    subtitle: "Import public channels, threads, and timestamps (DMs skipped by default)",
    mark: "slack",
  },
  {
    id: "discord",
    title: "Discord channel export (JSON or .zip)",
    subtitle: "Import guild channel messages, replies, and attachment names",
    mark: "discord",
  },
];

export function SocialMigrationDialog() {
  const openSurface = useMigrationModalStore((state) => state.openSurface);
  const initialSourceId = useMigrationModalStore((state) => state.initialSourceId);
  const open = openSurface === "social";
  const space = useWindowSpace();
  const fileRef = useRef<HTMLInputElement | null>(null);

  const [source, setSource] = useState<SocialSourceId | null>(null);
  const [parsed, setParsed] = useState<ParsedSocialExport | null>(null);
  const [selectedIds, setSelectedIds] = useState<Set<string>>(() => new Set());
  const [loading, setLoading] = useState(false);
  const [importing, setImporting] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [lastBatchId, setLastBatchId] = useState<string | null>(null);
  const [summary, setSummary] = useState<{ channels: number; messages: number } | null>(null);

  useEffect(() => {
    return registerMigrationUndoHandler("social", async (batch) => {
      const targetSpace = batch.spaceId || space?.id;
      if (!targetSpace) return;
      await apiRequest(
        `/spaces/${encodeURIComponent(targetSpace)}/channels/import/${encodeURIComponent(batch.id)}`,
        {
          method: "DELETE",
        },
      );
    });
  }, [space?.id]);

  useEffect(() => {
    if (!open) {
      setSource(null);
      setParsed(null);
      setSelectedIds(new Set());
      setError(null);
      setLastBatchId(null);
      setSummary(null);
      return;
    }
    if (initialSourceId === "slack" || initialSourceId === "discord") {
      setSource(initialSourceId);
    }
  }, [initialSourceId, open]);

  const handleFilePicked = async (file: File | undefined) => {
    if (!file || !source) return;
    setLoading(true);
    setError(null);
    try {
      const result =
        source === "slack"
          ? await parseSlackZipExport(await file.arrayBuffer())
          : await parseDiscordExport(file.name, await file.arrayBuffer());
      setParsed(result);
      setSelectedIds(new Set(result.channels.map((c) => c.id)));
    } catch (reason) {
      setError(errorText(reason));
      setParsed(null);
    } finally {
      setLoading(false);
    }
  };

  const handleImport = async () => {
    if (!space || !parsed || selectedIds.size === 0) return;
    setImporting(true);
    setError(null);
    const batchId = `soc_${crypto.randomUUID()}`;
    const chosen = parsed.channels.filter((c) => selectedIds.has(c.id));
    try {
      const res = await apiRequest<{
        batch_id: string;
        channel_count: number;
        message_count: number;
      }>(`/spaces/${encodeURIComponent(space.id)}/channels/import`, {
        method: "POST",
        body: JSON.stringify({
          import_batch_id: batchId,
          source: parsed.source,
          channels: chosen.map((ch) => ({
            name: ch.name,
            topic: ch.topic,
            messages: ch.messages.map((m) => ({
              external_id: m.externalId,
              author_name: m.authorName,
              text: m.text,
              timestamp: m.timestamp,
              thread_parent_id: m.threadParentId,
              attachments: m.attachments,
            })),
          })),
        }),
      });
      setLastBatchId(res.batch_id);
      setSummary({ channels: res.channel_count, messages: res.message_count });
      recordMigrationBatch({
        id: res.batch_id,
        surface: "social",
        source: parsed.source,
        label: `${res.channel_count} channel${res.channel_count === 1 ? "" : "s"}, ${res.message_count} messages in ${spaceNavigationName(space)}`,
        itemCount: res.channel_count,
        spaceId: space.id,
      });
      notify({
        message: `Imported ${res.channel_count} channel${res.channel_count === 1 ? "" : "s"} (${res.message_count} messages).`,
      });
    } catch (reason) {
      const msg = errorText(reason);
      setError(msg);
      notify({ tone: "error", message: msg });
    } finally {
      setImporting(false);
    }
  };

  const handleUndo = async () => {
    if (!space || !lastBatchId) return;
    setImporting(true);
    try {
      await apiRequest(
        `/spaces/${encodeURIComponent(space.id)}/channels/import/${encodeURIComponent(lastBatchId)}`,
        { method: "DELETE" },
      );
      markMigrationBatchUndone(lastBatchId);
      setLastBatchId(null);
      setSummary(null);
      notify({ message: "Channel import undone." });
    } catch (reason) {
      notify({ tone: "error", message: errorText(reason) });
    } finally {
      setImporting(false);
    }
  };

  return (
    <MigrationDialog
      open={open}
      onOpenChange={(next) => {
        if (!next) closeMigrationModal();
      }}
      size="lg"
      title="Import channels"
      description="Channel-only import requiring Space channel-manage permission. DMs are skipped and no fake user accounts are created."
      sources={SOCIAL_SOURCES}
      selectedSourceId={source}
      onSelectSource={(next) => {
        setSource(next as SocialSourceId | null);
        setParsed(null);
        setSelectedIds(new Set());
        setError(null);
        setLastBatchId(null);
        setSummary(null);
      }}
      busy={loading || importing}
      confirmLabel={`Import ${selectedIds.size || ""} channel${selectedIds.size === 1 ? "" : "s"}`.trim()}
      confirmDisabled={!space || selectedIds.size === 0 || Boolean(lastBatchId)}
      hideConfirm={Boolean(lastBatchId)}
      onConfirm={() => void handleImport()}
      onUndo={lastBatchId ? () => void handleUndo() : undefined}
    >
      <div className="grid gap-3">
        {space ? (
          <Surface tone="faint" radius="md" className="p-2.5">
            <Text size="meta" tone="muted">
              Target Space: {spaceNavigationName(space)}
            </Text>
          </Surface>
        ) : (
          <FieldError message="Switch to a Space before importing channels." />
        )}

        <FileInput
          ref={fileRef}
          accept={
            source === "slack"
              ? ".zip,application/zip"
              : ".json,.zip,application/json,application/zip"
          }
          onChange={(e) => {
            void handleFilePicked(e.target.files?.[0]);
            e.target.value = "";
          }}
        />

        <div>
          <Button variant="secondary" icon={Upload} onClick={() => fileRef.current?.click()}>
            {source === "slack" ? "Choose Slack .zip export" : "Choose Discord JSON or .zip"}
          </Button>
        </div>

        {error ? <FieldError message={error} /> : null}
        {loading ? <PaneLoading label="Reading workspace export" inline /> : null}

        {summary ? (
          <Surface tone="faint" radius="md" className="p-3">
            <Text size="meta" tone="bright">
              Created {summary.channels} channel{summary.channels === 1 ? "" : "s"} with{" "}
              {summary.messages} historical messages.
            </Text>
          </Surface>
        ) : parsed ? (
          <div className="grid gap-2">
            {parsed.skippedDms > 0 ? (
              <Text size="caption" tone="muted">
                Skipped {parsed.skippedDms} direct message conversation
                {parsed.skippedDms === 1 ? "" : "s"} (channel-only import).
              </Text>
            ) : null}
            <RowGroup>
              {parsed.channels.map((ch) => (
                <RowItem key={ch.id} multiline hover="row">
                  <Checkbox
                    checked={selectedIds.has(ch.id)}
                    aria-label={`Select #${ch.name}`}
                    onCheckedChange={() =>
                      setSelectedIds((prev) => {
                        const next = new Set(prev);
                        if (next.has(ch.id)) next.delete(ch.id);
                        else next.add(ch.id);
                        return next;
                      })
                    }
                  />
                  <div className="grid min-w-0 flex-1 gap-0.5">
                    <div className="flex items-center gap-1.5">
                      <Text size="control" weight="medium" tone="bright">
                        #{ch.name}
                      </Text>
                      <Badge>{ch.messages.length} msgs</Badge>
                    </div>
                    {ch.topic ? (
                      <Text size="caption" tone="muted">
                        {ch.topic}
                      </Text>
                    ) : null}
                  </div>
                </RowItem>
              ))}
            </RowGroup>
          </div>
        ) : null}
      </div>
    </MigrationDialog>
  );
}
