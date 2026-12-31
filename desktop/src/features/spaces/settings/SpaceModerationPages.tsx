import { useCallback, useEffect, useState, type ReactNode } from "react";
import { Ban, CheckCircle2, Flag, ScrollText, XCircle } from "lucide-react";
import {
  Badge,
  Button,
  EmptyState,
  ErrorState,
  OptionSelect,
  PaneLoading,
  Segment,
  SegmentTrack,
  Surface,
  Text,
  notify,
} from "@misty-ui/desktop";
import type { Space, SpaceMember } from "@/features/spaces/api/dto/entities";
import type { AuditLogEntry, SpaceBan, SpaceReport } from "@misty/work/spaces/moderationApi";
import { reportReasonChoices } from "@misty/work/spaces/moderationApi";
import { spacesAPI } from "@/features/spaces/api/api";
import { ChatAvatar } from "@/features/spaces/chat/components/ChatAvatar";
import { spansToText } from "@/features/spaces/chat/components/messageText";

const dateTimeFmt = new Intl.DateTimeFormat(undefined, {
  month: "short",
  day: "numeric",
  year: "numeric",
  hour: "numeric",
  minute: "2-digit",
});

const reasonLabel = (reason: string) =>
  reportReasonChoices.find((item) => item.value === reason)?.label ?? reason;

export function SpaceReportsPage({
  space,
  bar,
}: {
  space: Space;
  bar?: (controls: { start?: ReactNode; actions?: ReactNode }) => ReactNode;
}) {
  const [status, setStatus] = useState<"open" | "settled" | "all">("open");
  const [reports, setReports] = useState<SpaceReport[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState("");
  const [settlingId, setSettlingId] = useState("");

  const load = useCallback(async () => {
    setLoading(true);
    setError("");
    try {
      const items = await spacesAPI.reports(space.id, { status });
      setReports(items);
    } catch (err) {
      setError(err instanceof Error ? err.message : "Could not load reports.");
    } finally {
      setLoading(false);
    }
  }, [space.id, status]);

  useEffect(() => {
    void load();
  }, [load]);

  const settle = async (report: SpaceReport, nextStatus: "actioned" | "dismissed") => {
    if (settlingId) return;
    setSettlingId(report.id);
    try {
      const updated = await spacesAPI.settleReport(space.id, report.id, nextStatus);
      setReports((current) =>
        status === "open"
          ? current.filter((item) => item.id !== report.id)
          : current.map((item) => (item.id === report.id ? updated : item)),
      );
      notify({
        message: nextStatus === "actioned" ? "Report marked as actioned." : "Report dismissed.",
      });
    } catch (err) {
      notify({
        message: err instanceof Error ? err.message : "Could not settle report.",
        tone: "error",
      });
    } finally {
      setSettlingId("");
    }
  };

  return (
    <div className="flex flex-col gap-4">
      {bar?.({
        start: (
          <Text as="h2" size="control" weight="semibold" tone="bright">
            Reports
          </Text>
        ),
      })}
      <div className="flex items-center justify-between gap-2">
        <SegmentTrack role="tablist" aria-label="Report status">
          <Segment role="tab" aria-selected={status === "open"} onClick={() => setStatus("open")}>
            Open
          </Segment>
          <Segment
            role="tab"
            aria-selected={status === "settled"}
            onClick={() => setStatus("settled")}
          >
            Settled
          </Segment>
          <Segment role="tab" aria-selected={status === "all"} onClick={() => setStatus("all")}>
            All
          </Segment>
        </SegmentTrack>
      </div>

      {loading ? (
        <PaneLoading label="Loading reports" inline />
      ) : error ? (
        <ErrorState
          inline
          title="Could not load reports"
          line={error}
          action={{ label: "Try again", variant: "secondary", onClick: () => void load() }}
        />
      ) : reports.length === 0 ? (
        <EmptyState
          inline
          icon={Flag}
          title={status === "open" ? "No open reports" : "No reports here"}
        />
      ) : (
        <div className="flex flex-col gap-2.5">
          {reports.map((report) => (
            <Surface
              key={report.id}
              tone="card"
              radius="md"
              className="flex flex-col gap-2.5 p-3.5"
            >
              <div className="flex items-center justify-between gap-2">
                <div className="flex items-center gap-2">
                  <ChatAvatar
                    id={report.reported.user_id}
                    name={report.reported.username}
                    size="xs"
                  />
                  <Text size="control" weight="semibold" tone="bright">
                    {report.reported.username}
                  </Text>
                  <Badge tone="amber">{reasonLabel(report.reason)}</Badge>
                  {report.status !== "open" ? (
                    <Badge
                      tone={report.status === "actioned" ? "blue" : undefined}
                      variant={report.status === "actioned" ? undefined : "secondary"}
                    >
                      {report.status === "actioned" ? "Actioned" : "Dismissed"}
                    </Badge>
                  ) : null}
                </div>
                <Text size="caption" tone="muted">
                  {dateTimeFmt.format(new Date(report.created_at))}
                </Text>
              </div>
              {report.note ? (
                <Text size="meta" tone="default" wrap>
                  {report.note}
                </Text>
              ) : null}
              {report.message ? (
                <Surface
                  tone="page"
                  radius="sm"
                  className="border-l-2 border-edge-strong px-3 py-2"
                >
                  <Text size="meta" tone="default" wrap className="whitespace-pre-wrap">
                    {spansToText(report.message.content) || "Attachment"}
                  </Text>
                  {report.files.length > 0 ? (
                    <Text size="caption" tone="muted" className="mt-1">
                      {`Attachments: ${report.files.map((f) => f.display_name).join(", ")}`}
                    </Text>
                  ) : null}
                </Surface>
              ) : null}
              {report.status === "open" ? (
                <div className="flex items-center justify-end gap-1.5">
                  <Button
                    type="button"
                    variant="quiet"
                    icon={XCircle}
                    disabled={settlingId === report.id}
                    onClick={() => void settle(report, "dismissed")}
                  >
                    Dismiss
                  </Button>
                  <Button
                    type="button"
                    variant="primary"
                    icon={CheckCircle2}
                    disabled={settlingId === report.id}
                    onClick={() => void settle(report, "actioned")}
                  >
                    Mark actioned
                  </Button>
                </div>
              ) : null}
            </Surface>
          ))}
        </div>
      )}
    </div>
  );
}

export function SpaceAuditLogPage({
  space,
  members,
  bar,
}: {
  space: Space;
  members: SpaceMember[];
  bar?: (controls: { start?: ReactNode; actions?: ReactNode }) => ReactNode;
}) {
  const [category, setCategory] = useState("all");
  const [actorId, setActorId] = useState("");
  const [entries, setEntries] = useState<AuditLogEntry[]>([]);
  const [loading, setLoading] = useState(true);
  const [loadingMore, setLoadingMore] = useState(false);
  const [hasMore, setHasMore] = useState(false);
  const [error, setError] = useState("");

  const load = useCallback(
    async (before = 0, append = false) => {
      if (append) setLoadingMore(true);
      else setLoading(true);
      setError("");
      try {
        const page = await spacesAPI.auditLog(space.id, {
          category: category === "all" ? undefined : category,
          actor_user_id: actorId || undefined,
          before: before || undefined,
          limit: 50,
        });
        setEntries((current) => (append ? [...current, ...page] : page));
        setHasMore(page.length === 50);
      } catch (err) {
        setError(err instanceof Error ? err.message : "Could not load audit log.");
      } finally {
        setLoading(false);
        setLoadingMore(false);
      }
    },
    [space.id, category, actorId],
  );

  useEffect(() => {
    void load(0, false);
  }, [load]);

  return (
    <div className="flex flex-col gap-4">
      {bar?.({
        start: (
          <Text as="h2" size="control" weight="semibold" tone="bright">
            Audit log
          </Text>
        ),
      })}
      <div className="flex items-center gap-2">
        <OptionSelect
          value={category}
          onValueChange={setCategory}
          options={[
            { value: "all", label: "All activity" },
            { value: "members", label: "Members" },
            { value: "roles", label: "Roles" },
            { value: "channels", label: "Channels" },
            { value: "messages", label: "Messages" },
            { value: "invites", label: "Invites" },
            { value: "moderation", label: "Moderation" },
            { value: "space", label: "Space" },
          ]}
        />
        <OptionSelect
          value={actorId}
          onValueChange={setActorId}
          options={[
            { value: "", label: "Everyone" },
            ...members.map((m) => ({ value: m.user_id, label: m.name })),
          ]}
        />
      </div>

      {loading ? (
        <PaneLoading label="Loading audit log" inline />
      ) : error ? (
        <ErrorState
          inline
          title="Could not load audit log"
          line={error}
          action={{ label: "Try again", variant: "secondary", onClick: () => void load(0, false) }}
        />
      ) : entries.length === 0 ? (
        <EmptyState inline icon={ScrollText} title="No matching activity" />
      ) : (
        <div className="flex flex-col gap-1.5">
          {entries.map((entry) => (
            <Surface
              key={entry.id}
              tone="card"
              radius="md"
              className="flex items-center justify-between gap-3 px-3 py-2.5"
            >
              <div className="flex min-w-0 items-center gap-2.5">
                <ChatAvatar
                  id={entry.actor_user_id || entry.actor_name}
                  name={entry.actor_name}
                  size="xs"
                />
                <div className="flex min-w-0 flex-col">
                  <div className="flex items-center gap-1.5">
                    <Text size="control" weight="semibold" tone="bright">
                      {entry.actor_name}
                    </Text>
                    <Text size="control" tone="default">
                      {entry.summary}
                    </Text>
                  </div>
                  <Text size="caption" tone="muted">
                    {dateTimeFmt.format(new Date(entry.created_at))}
                  </Text>
                </div>
              </div>
              <Badge>{entry.category}</Badge>
            </Surface>
          ))}
          {hasMore ? (
            <div className="flex justify-center pt-2">
              <Button
                type="button"
                variant="secondary"
                disabled={loadingMore}
                onClick={() => {
                  const oldest = entries[entries.length - 1];
                  if (oldest) void load(oldest.id, true);
                }}
              >
                Load older entries
              </Button>
            </div>
          ) : null}
        </div>
      )}
    </div>
  );
}

export function SpaceBansPage({
  space,
  bar,
}: {
  space: Space;
  bar?: (controls: { start?: ReactNode; actions?: ReactNode }) => ReactNode;
}) {
  const [bans, setBans] = useState<SpaceBan[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState("");
  const [busyId, setBusyId] = useState("");

  const load = useCallback(async () => {
    setLoading(true);
    setError("");
    try {
      setBans(await spacesAPI.bans(space.id));
    } catch (err) {
      setError(err instanceof Error ? err.message : "Could not load bans.");
    } finally {
      setLoading(false);
    }
  }, [space.id]);

  useEffect(() => {
    void load();
  }, [load]);

  const unban = async (ban: SpaceBan) => {
    if (busyId) return;
    setBusyId(ban.user_id);
    try {
      await spacesAPI.unbanMember(space.id, ban.user_id);
      setBans((current) => current.filter((item) => item.user_id !== ban.user_id));
      notify({
        message: `Unbanned ${ban.username}.`,
        action: {
          label: "Undo",
          onSelect: () => {
            void spacesAPI
              .banMember(space.id, { user_id: ban.user_id, reason: ban.reason || undefined })
              .then(() => void load())
              .catch(() => undefined);
          },
        },
      });
    } catch (err) {
      notify({
        message: err instanceof Error ? err.message : `Could not unban ${ban.username}.`,
        tone: "error",
      });
    } finally {
      setBusyId("");
    }
  };

  return (
    <div className="flex flex-col gap-4">
      {bar?.({
        start: (
          <Text as="h2" size="control" weight="semibold" tone="bright">
            Bans
          </Text>
        ),
      })}
      {loading ? (
        <PaneLoading label="Loading bans" inline />
      ) : error ? (
        <ErrorState
          inline
          title="Could not load bans"
          line={error}
          action={{ label: "Try again", variant: "secondary", onClick: () => void load() }}
        />
      ) : bans.length === 0 ? (
        <EmptyState inline icon={Ban} title="No banned people" />
      ) : (
        <div className="flex flex-col gap-2">
          {bans.map((ban) => (
            <Surface
              key={ban.user_id}
              tone="card"
              radius="md"
              className="flex items-center justify-between gap-3 px-3.5 py-2.5"
            >
              <div className="flex min-w-0 items-center gap-2.5">
                <ChatAvatar id={ban.user_id} name={ban.username} size="sm" />
                <div className="flex min-w-0 flex-col">
                  <Text size="control" weight="semibold" tone="bright">
                    {ban.username}
                  </Text>
                  <Text size="caption" tone="muted" wrap>
                    {[
                      ban.reason || "No reason given",
                      ban.banned_by_name ? `Banned by ${ban.banned_by_name}` : "",
                      dateTimeFmt.format(new Date(ban.created_at)),
                    ]
                      .filter(Boolean)
                      .join(", ")}
                  </Text>
                </div>
              </div>
              <Button
                type="button"
                variant="secondary"
                disabled={busyId === ban.user_id}
                onClick={() => void unban(ban)}
              >
                Unban
              </Button>
            </Surface>
          ))}
        </div>
      )}
    </div>
  );
}
