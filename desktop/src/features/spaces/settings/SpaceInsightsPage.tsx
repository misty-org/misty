import { useCallback, useEffect, useState, type ReactNode } from "react";
import { Hash, RefreshCw } from "lucide-react";
import {
  Button,
  ListRow,
  PaneLoading,
  RowGroupStack,
  SettingsSection,
  Surface,
  Text,
} from "@misty-ui/desktop";
import type { Space, SpaceAnalytics } from "@/features/spaces/api/dto/entities";
import { spacesAPI } from "@/features/spaces/api/api";

export function SpaceInsightsPage({
  space,
  bar,
}: {
  space: Space;
  bar?: (controls: { start?: ReactNode; actions?: ReactNode }) => ReactNode;
}) {
  const [data, setData] = useState<SpaceAnalytics | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState("");

  const load = useCallback(async () => {
    setLoading(true);
    setError("");
    try {
      const next = await spacesAPI.spaceAnalytics(space.id);
      setData(next);
    } catch (err) {
      setError(err instanceof Error ? err.message : "Could not load Space insights.");
    } finally {
      setLoading(false);
    }
  }, [space.id]);

  useEffect(() => {
    void load();
  }, [load]);

  const maxDaily = data ? Math.max(1, ...data.daily_messages.map((item) => item.count)) : 1;

  return (
    <>
      {bar?.({
        start: (
          <Text as="h2" size="control" weight="semibold" tone="bright">
            Insights
          </Text>
        ),
        actions: (
          <Button
            type="button"
            variant="quiet"
            icon={RefreshCw}
            disabled={loading}
            onClick={() => void load()}
          >
            Refresh
          </Button>
        ),
      })}
      {loading && !data ? (
        <PaneLoading label="Loading Space insights" inline />
      ) : error && !data ? (
        <Surface tone="card" radius="md" className="p-4">
          <Text size="meta" tone="failed">
            {error}
          </Text>
        </Surface>
      ) : data ? (
        <RowGroupStack>
          <SettingsSection
            title="Overview"
            description="Counts reflect channels you have permission to read; private channels you cannot see and direct messages are excluded."
          >
            <div className="grid grid-cols-2 gap-3 sm:grid-cols-4">
              <StatCard label="Members" value={data.member_count} />
              <StatCard label="Active senders (7d)" value={data.active_senders_7d} />
              <StatCard label="Messages (7d)" value={data.messages_7d} />
              <StatCard label="Messages (30d)" value={data.messages_30d} />
            </div>
          </SettingsSection>

          <SettingsSection title="Daily messages" description="Last 14 days (UTC)">
            <Surface tone="card" radius="md" className="p-4">
              <div
                className="flex h-32 items-end gap-1.5"
                role="img"
                aria-label="Daily messages over the last 14 days"
              >
                {data.daily_messages.map((entry) => {
                  const pct = Math.max(4, Math.round((entry.count / maxDaily) * 100));
                  return (
                    <div
                      key={entry.date}
                      className="flex h-full flex-1 flex-col items-center justify-end gap-1"
                    >
                      <Text size="caption" tone="muted" className="tabular-nums">
                        {entry.count > 0 ? String(entry.count) : ""}
                      </Text>
                      <div
                        className="w-full rounded-t-sm bg-control-active"
                        style={{ height: `${pct}%` }}
                      />
                      <Text size="caption" tone="muted" className="tabular-nums">
                        {entry.date.slice(8)}
                      </Text>
                    </div>
                  );
                })}
              </div>
            </Surface>
          </SettingsSection>

          <SettingsSection
            title="Busiest channels"
            description="Top readable channels over the last 30 days"
          >
            {data.busy_channels.length === 0 ? (
              <Surface tone="card" radius="md" className="p-4">
                <Text size="meta" tone="muted">
                  No channel messages in the last 30 days.
                </Text>
              </Surface>
            ) : (
              <div className="flex flex-col gap-1">
                {data.busy_channels.map((ch) => (
                  <ListRow
                    key={ch.conversation_id || "__general__"}
                    leading={<Hash aria-hidden="true" />}
                    label={`#${ch.title}`}
                    description={`${ch.unique_senders} ${ch.unique_senders === 1 ? "person" : "people"} posted`}
                    trailing={
                      <Text size="meta" weight="semibold" tone="bright" className="tabular-nums">
                        {ch.message_count === 1 ? "1 message" : `${ch.message_count} messages`}
                      </Text>
                    }
                  />
                ))}
              </div>
            )}
          </SettingsSection>
        </RowGroupStack>
      ) : null}
    </>
  );
}

function StatCard({ label, value }: { label: string; value: number }) {
  return (
    <Surface tone="card" radius="md" className="flex flex-col gap-1 border border-edge-faint p-3">
      <Text size="caption" tone="muted">
        {label}
      </Text>
      <Text size="page" weight="semibold" tone="bright" className="tabular-nums">
        {value.toLocaleString()}
      </Text>
    </Surface>
  );
}
