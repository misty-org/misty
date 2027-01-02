import { useEffect, useRef, useState } from "react";
import { Link2, Upload } from "lucide-react";
import {
  Badge,
  Button,
  Checkbox,
  Field,
  FieldError,
  FileInput,
  Input,
  MigrationDialog,
  PaneLoading,
  RowGroup,
  RowItem,
  Surface,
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
} from "@features/account/migrations";
import { invoke } from "@api/native/invoke";
import { errorText } from "@shared/lib/format";
import { hasTauriInternals } from "@shared/platform/tauri";
import { calendarAPI } from "./api/calendarApi";
import { useCalendarStore } from "./calendarStore";
import { parseIcsText, useCalendarFeedsStore, type ParsedIcsEvent } from "./icsParser";

type CalendarSourceId = "ics-file" | "ics-feed" | "apple-calendar";

const CALENDAR_SOURCES: readonly MigrationSourceItem[] = [
  {
    id: "ics-file",
    title: "Google Calendar, Outlook or .ics file",
    subtitle: "Import an exported .ics file with recurring rules and timezones preserved",
    mark: "google-calendar",
  },
  {
    id: "ics-feed",
    title: "Read-only .ics feed URL",
    subtitle: "Poll a public HTTPS iCalendar feed locally (private networks blocked)",
    icon: <Link2 aria-hidden="true" />,
  },
  {
    id: "apple-calendar",
    title: "Apple Calendar (macOS)",
    subtitle: "Read-only copy of upcoming events from Apple Calendar on this Mac",
    mark: "apple-calendar",
  },
];

interface AppleEventPayload {
  uid: string;
  calendarName: string;
  title: string;
  startIso: string;
  endIso: string;
  allDay: boolean;
  location?: string | null;
  note?: string | null;
}

export function CalendarMigrationDialog() {
  const openSurface = useMigrationModalStore((state) => state.openSurface);
  const initialSourceId = useMigrationModalStore((state) => state.initialSourceId);
  const open = openSurface === "calendar";

  const timezone = useCalendarStore(
    (s) => s.settings?.timezone || Intl.DateTimeFormat().resolvedOptions().timeZone || "UTC",
  );
  const reloadCalendar = useCalendarStore((s) => s.loadWeek);
  const feeds = useCalendarFeedsStore((s) => s.value);

  const fileRef = useRef<HTMLInputElement | null>(null);
  const [source, setSource] = useState<CalendarSourceId | null>(null);
  const [feedUrl, setFeedUrl] = useState("");
  const [feedName, setFeedName] = useState("");
  const [events, setEvents] = useState<ParsedIcsEvent[]>([]);
  const [selectedIdx, setSelectedIdx] = useState<Set<number>>(() => new Set());
  const [loading, setLoading] = useState(false);
  const [importing, setImporting] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [note, setNote] = useState<string | null>(null);
  const [createdIds, setCreatedIds] = useState<string[]>([]);
  const [lastBatchId, setLastBatchId] = useState<string | null>(null);

  useEffect(() => {
    return registerMigrationUndoHandler("calendar", async (batch) => {
      const ids = Array.isArray(batch.meta?.eventIds) ? (batch.meta.eventIds as string[]) : [];
      for (const id of ids) {
        await calendarAPI.trashEvent(id).catch(() => {});
      }
      void reloadCalendar();
    });
  }, [reloadCalendar]);

  useEffect(() => {
    if (!open) {
      setSource(null);
      setFeedUrl("");
      setFeedName("");
      setEvents([]);
      setSelectedIdx(new Set());
      setError(null);
      setNote(null);
      setCreatedIds([]);
      setLastBatchId(null);
      return;
    }
    if (
      initialSourceId === "ics-file" ||
      initialSourceId === "ics-feed" ||
      initialSourceId === "apple-calendar"
    ) {
      setSource(initialSourceId);
    }
  }, [initialSourceId, open]);

  const applyEvents = (parsed: ParsedIcsEvent[]) => {
    setEvents(parsed);
    setSelectedIdx(new Set(parsed.map((_, i) => i)));
  };

  const loadAppleCalendar = async () => {
    if (!hasTauriInternals()) {
      setNote("Apple Calendar discovery requires Misty Desktop on macOS.");
      return;
    }
    setLoading(true);
    setError(null);
    setNote(null);
    try {
      const res = await invoke<{
        supported: boolean;
        events: AppleEventPayload[];
        note?: string;
      }>("calendar_apple_discover");
      if (res.note) setNote(res.note);
      applyEvents(
        res.events.map((ev, idx) => ({
          uid: ev.uid || `apple-${idx}`,
          title: ev.title || "Untitled event",
          startAt: ev.startIso,
          endAt: ev.endIso,
          allDay: ev.allDay,
          timezone,
          location: ev.location ?? undefined,
          note: ev.note ?? undefined,
        })),
      );
    } catch (reason) {
      setError(errorText(reason));
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    if (open && source === "apple-calendar") {
      void loadAppleCalendar();
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open, source]);

  const handleFilePicked = async (file: File | undefined) => {
    if (!file) return;
    setError(null);
    try {
      const text = await file.text();
      applyEvents(parseIcsText(text, timezone));
    } catch (reason) {
      setError(errorText(reason));
    }
  };

  const handleFetchFeed = async () => {
    const trimmed = feedUrl.trim();
    if (!trimmed) return;
    setLoading(true);
    setError(null);
    try {
      if (!hasTauriInternals()) {
        throw new Error("Calendar feed polling requires Misty Desktop.");
      }
      const text = await invoke<string>("calendar_ics_fetch_url", { url: trimmed });
      applyEvents(parseIcsText(text, timezone));
    } catch (reason) {
      setError(errorText(reason));
    } finally {
      setLoading(false);
    }
  };

  const handleImport = async () => {
    if (selectedIdx.size === 0 || !source) return;
    setImporting(true);
    setError(null);
    const chosen = events.filter((_, idx) => selectedIdx.has(idx));
    const batchId = `cal_${crypto.randomUUID()}`;
    const made: string[] = [];
    try {
      for (const ev of chosen) {
        const created = await calendarAPI.createEvent({
          kind: "event",
          title: ev.title,
          start_at: ev.startAt,
          end_at: ev.endAt,
          all_day: ev.allDay,
          recurrence: ev.recurrence,
          location: ev.location,
          note: ev.note,
          link: ev.link,
          source_site: source,
          source_id: ev.uid,
        });
        if (created?.id) made.push(created.id);
      }

      if (source === "ics-feed" && feedUrl.trim()) {
        const url = feedUrl.trim();
        useCalendarFeedsStore.getState().set((current) => [
          {
            id: `feed_${crypto.randomUUID()}`,
            url,
            name: feedName.trim() || new URL(url).hostname,
            lastSyncedAt: Date.now(),
            eventCount: made.length,
          },
          ...current.filter((item) => item.url !== url),
        ]);
      }

      setCreatedIds(made);
      setLastBatchId(batchId);
      recordMigrationBatch({
        id: batchId,
        surface: "calendar",
        source,
        label: `${made.length} calendar event${made.length === 1 ? "" : "s"}`,
        itemCount: made.length,
        meta: { eventIds: made },
      });
      void reloadCalendar();
      notify({ message: `Imported ${made.length} event${made.length === 1 ? "" : "s"}.` });
    } catch (reason) {
      const msg = errorText(reason);
      setError(msg);
      notify({ tone: "error", message: msg });
    } finally {
      setImporting(false);
    }
  };

  const handleUndo = async () => {
    if (!lastBatchId || createdIds.length === 0) return;
    setImporting(true);
    try {
      for (const id of createdIds) {
        await calendarAPI.trashEvent(id).catch(() => {});
      }
      markMigrationBatchUndone(lastBatchId);
      setCreatedIds([]);
      setLastBatchId(null);
      void reloadCalendar();
      notify({ message: "Calendar import undone." });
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
      title="Import calendar"
      description="Import events with recurring rules and timezones into your personal Calendar."
      sources={CALENDAR_SOURCES}
      selectedSourceId={source}
      onSelectSource={(next) => {
        setSource(next as CalendarSourceId | null);
        setEvents([]);
        setSelectedIdx(new Set());
        setError(null);
        setNote(null);
        setLastBatchId(null);
      }}
      busy={loading || importing}
      confirmLabel={`Import ${selectedIdx.size || ""} event${selectedIdx.size === 1 ? "" : "s"}`.trim()}
      confirmDisabled={selectedIdx.size === 0 || Boolean(lastBatchId)}
      hideConfirm={Boolean(lastBatchId)}
      onConfirm={() => void handleImport()}
      onUndo={lastBatchId ? () => void handleUndo() : undefined}
    >
      <div className="grid gap-3">
        <FileInput
          ref={fileRef}
          accept=".ics,text/calendar"
          onChange={(e) => {
            void handleFilePicked(e.target.files?.[0]);
            e.target.value = "";
          }}
        />

        {source === "ics-file" ? (
          <div className="flex items-center gap-2">
            <Button variant="secondary" icon={Upload} onClick={() => fileRef.current?.click()}>
              Choose .ics file
            </Button>
          </div>
        ) : source === "ics-feed" ? (
          <div className="grid gap-2.5">
            <div className="grid gap-2 sm:grid-cols-2">
              <Field label="HTTPS .ics feed URL">
                <Input
                  value={feedUrl}
                  placeholder="https://calendar.google.com/calendar/ical/.../basic.ics"
                  onChange={(e) => setFeedUrl(e.target.value)}
                />
              </Field>
              <Field label="Feed name (optional)">
                <Input
                  value={feedName}
                  placeholder="Work calendar"
                  onChange={(e) => setFeedName(e.target.value)}
                />
              </Field>
            </div>
            <div>
              <Button
                variant="secondary"
                disabled={loading || !feedUrl.trim()}
                onClick={() => void handleFetchFeed()}
              >
                Preview feed
              </Button>
            </div>
            {feeds.length > 0 ? (
              <Text size="caption" tone="muted">
                {feeds.length} saved local feed subscription{feeds.length === 1 ? "" : "s"} on this
                computer.
              </Text>
            ) : null}
          </div>
        ) : null}

        {note ? (
          <Surface tone="faint" radius="md" className="p-2.5">
            <Text size="meta" tone="muted" wrap>
              {note}
            </Text>
          </Surface>
        ) : null}

        {error ? <FieldError message={error} /> : null}
        {loading ? <PaneLoading label="Reading calendar" inline /> : null}

        {lastBatchId ? (
          <Surface tone="faint" radius="md" className="p-3">
            <Text size="meta" tone="bright">
              Imported {createdIds.length} event{createdIds.length === 1 ? "" : "s"} into your
              Calendar.
            </Text>
          </Surface>
        ) : events.length > 0 ? (
          <div className="grid gap-2">
            <div className="flex items-center justify-between gap-2">
              <label className="flex items-center gap-2">
                <Checkbox
                  checked={selectedIdx.size === events.length}
                  onCheckedChange={(checked) =>
                    setSelectedIdx(checked ? new Set(events.map((_, i) => i)) : new Set())
                  }
                />
                <Text size="meta" tone="muted">
                  Select all ({events.length})
                </Text>
              </label>
              <Text size="meta" tone="muted">
                {selectedIdx.size} selected
              </Text>
            </div>
            <RowGroup>
              {events.slice(0, 100).map((ev, idx) => (
                <RowItem key={`${ev.uid}:${idx}`} multiline hover="row">
                  <Checkbox
                    checked={selectedIdx.has(idx)}
                    aria-label={`Select ${ev.title}`}
                    onCheckedChange={() =>
                      setSelectedIdx((prev) => {
                        const next = new Set(prev);
                        if (next.has(idx)) next.delete(idx);
                        else next.add(idx);
                        return next;
                      })
                    }
                  />
                  <div className="grid min-w-0 flex-1 gap-0.5">
                    <div className="flex items-center gap-1.5">
                      <Text size="control" weight="medium" tone="bright" className="min-w-0">
                        {ev.title}
                      </Text>
                      {ev.recurrence?.freq ? <Badge>{ev.recurrence.freq}</Badge> : null}
                      {ev.allDay ? <Badge>All day</Badge> : null}
                    </div>
                    <Text size="caption" tone="muted">
                      {[ev.startAt.slice(0, 10), ev.location].filter(Boolean).join(", ")}
                    </Text>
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
