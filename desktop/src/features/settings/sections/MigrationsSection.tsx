import { useCallback, useEffect, useState } from "react";
import {
  Button,
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuTrigger,
  Mark,
  MenuItem,
  MenuTrigger,
  Text,
  notify,
} from "@misty-ui/desktop";
import {
  dismissedMigrationCardCount,
  MIGRATION_SURFACE_ORDER,
  MIGRATION_SURFACES,
  openMigrationModal,
  restoreAllMigrationCards,
  runMigrationBatchUndo,
  useMigrationCardsStore,
  useMigrationHistoryStore,
  type MigrationBatchRecord,
} from "@features/account/migrations";
import { agentAccountId } from "@features/agents/runEvents";
import { listImports, undoImport, type ImportSummary } from "@api/native/sessionImport";
import { DesktopSettingsRow as Row } from "@features/settings/components/DesktopSettingsUI";
import { errorText } from "@shared/lib/format";

function formatBatchSummary(item: ImportSummary): string {
  const parts: string[] = [];
  if (item.chats > 0) parts.push(`${item.chats} chat${item.chats === 1 ? "" : "s"}`);
  if (item.skills > 0) parts.push(`${item.skills} skill${item.skills === 1 ? "" : "s"}`);
  if (item.instructions > 0) parts.push(`${item.instructions} instructions`);
  if (item.servers > 0) parts.push(`${item.servers} MCP server${item.servers === 1 ? "" : "s"}`);
  return parts.join(", ") || "Imported setup";
}

export function MigrationsSection() {
  const dismissed = useMigrationCardsStore((state) => state.value);
  const dismissedCount = dismissedMigrationCardCount(dismissed);
  const batches = useMigrationHistoryStore((state) => state.value);
  const activeBatches = batches.filter((item) => !item.undone);

  const [agentImports, setAgentImports] = useState<ImportSummary[]>([]);
  const [undoingId, setUndoingId] = useState<string | null>(null);

  const loadAgentImports = useCallback(async () => {
    const account = agentAccountId();
    const list = await listImports(account || undefined).catch(() => []);
    setAgentImports(list);
  }, []);

  useEffect(() => {
    void loadAgentImports();
  }, [loadAgentImports]);

  const handleRestoreCards = () => {
    restoreAllMigrationCards();
    notify({ message: "Sidebar import cards restored." });
  };

  const handleUndoAgentImport = async (id: string) => {
    setUndoingId(id);
    try {
      const account = agentAccountId();
      await undoImport(account || undefined, id);
      notify({ message: "Import undone." });
      await loadAgentImports();
    } catch (reason) {
      notify({ tone: "error", message: errorText(reason) });
    } finally {
      setUndoingId(null);
    }
  };

  const handleUndoBatch = async (batch: MigrationBatchRecord) => {
    setUndoingId(batch.id);
    try {
      const handled = await runMigrationBatchUndo(batch);
      if (handled) {
        notify({ message: `Undid ${batch.label}.` });
      } else {
        notify({ tone: "error", message: `Open ${MIGRATION_SURFACES[batch.surface].label} to undo this import.` });
      }
    } catch (reason) {
      notify({ tone: "error", message: errorText(reason) });
    } finally {
      setUndoingId(null);
    }
  };

  return (
    <>
      <Row
        label="Sidebar import cards"
        description={
          dismissedCount > 0
            ? `${dismissedCount} sidebar card${dismissedCount === 1 ? "" : "s"} currently hidden.`
            : "All sidebar import cards are currently visible."
        }
      >
        <Button
          variant="secondary"
          disabled={dismissedCount === 0}
          onClick={handleRestoreCards}
        >
          Restore cards
        </Button>
      </Row>

      <Row
        label="Import into Misty"
        description="Launch any surface's migration dialog directly."
      >
        <DropdownMenu>
          <DropdownMenuTrigger asChild>
            <MenuTrigger label="Import into Misty" value="Choose surface" />
          </DropdownMenuTrigger>
          <DropdownMenuContent align="end">
            {MIGRATION_SURFACE_ORDER.map((surfaceId) => {
              const spec = MIGRATION_SURFACES[surfaceId];
              return (
                <MenuItem
                  key={surfaceId}
                  icon={<Mark of={spec.marks[0]} size={15} />}
                  label={spec.label}
                  onSelect={() => openMigrationModal(surfaceId)}
                />
              );
            })}
          </DropdownMenuContent>
        </DropdownMenu>
      </Row>

      {agentImports.map((entry) => (
        <Row
          key={`agent:${entry.id}`}
          label="Agents & Build import"
          description={`${formatBatchSummary(entry)} (${new Date(entry.at).toLocaleDateString()})`}
        >
          <Button
            variant="quiet"
            disabled={undoingId !== null}
            onClick={() => void handleUndoAgentImport(entry.id)}
          >
            Undo
          </Button>
        </Row>
      ))}

      {activeBatches.map((batch) => (
        <Row
          key={`batch:${batch.id}`}
          label={`${MIGRATION_SURFACES[batch.surface].label} import`}
          description={`${batch.label} (${new Date(batch.at).toLocaleDateString()})`}
        >
          <Text size="caption" tone="muted">
            {batch.itemCount} item{batch.itemCount === 1 ? "" : "s"}
          </Text>
          <Button
            variant="quiet"
            disabled={undoingId !== null}
            onClick={() => void handleUndoBatch(batch)}
          >
            Undo
          </Button>
        </Row>
      ))}
    </>
  );
}

export default MigrationsSection;
