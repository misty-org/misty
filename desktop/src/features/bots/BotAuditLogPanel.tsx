import { useCallback, useEffect, useMemo, useState } from "react";
import { RefreshCw } from "lucide-react";
import {
  ActivitySection,
  Badge,
  IconButton,
  RowTools,
  Surface,
  Text,
  notify,
} from "@misty-ui/desktop";
import { createBotJobsApi, type BotAuditLogEntry } from "@misty/agent-kit/bots/botJobsApi";
import { apiRequest } from "@api/client/request";
import { errorText } from "@shared/lib/format";

export function BotAuditLogPanel({
  botId,
  deviceNameOf,
}: {
  botId: string;
  deviceNameOf: (deviceId: string) => string;
}) {
  const jobsApi = useMemo(() => createBotJobsApi(apiRequest), []);
  const [entries, setEntries] = useState<BotAuditLogEntry[]>([]);
  const [loading, setLoading] = useState(false);

  const load = useCallback(async () => {
    setLoading(true);
    try {
      const rows = await jobsApi.listAuditLog(botId, { limit: 40 });
      setEntries(rows);
    } catch (err) {
      notify({ tone: "error", message: errorText(err) });
    } finally {
      setLoading(false);
    }
  }, [botId, jobsApi]);

  useEffect(() => {
    void load();
  }, [load]);

  return (
    <ActivitySection
      title="Audit log"
      subject={entries.length > 0 ? String(entries.length) : undefined}
      end={
        <RowTools>
          <IconButton label="Refresh audit log" disabled={loading} onClick={() => void load()}>
            <RefreshCw />
          </IconButton>
        </RowTools>
      }
    >
      <div className="flex flex-col gap-2" data-testid="bot-audit-log-panel">
        {entries.length === 0 ? (
          <Text size="meta" tone="muted">
            No recorded Bot events yet.
          </Text>
        ) : (
          entries.map((entry) => (
            <Surface
              key={entry.id}
              tone="faint"
              edge="hairline"
              radius="lg"
              className="flex flex-col gap-1 p-2.5"
            >
              <div className="flex items-center justify-between gap-2">
                <Badge variant="outline">{entry.event_kind.replace(/[._]/g, " ")}</Badge>
                <Text size="caption" tone="muted">
                  {new Date(entry.created_at).toLocaleString()}
                </Text>
              </div>
              <Text size="meta" wrap>
                {entry.summary}
              </Text>
              {entry.device_id ? (
                <Text size="caption" tone="muted">
                  {deviceNameOf(entry.device_id)}
                </Text>
              ) : null}
            </Surface>
          ))
        )}
      </div>
    </ActivitySection>
  );
}
