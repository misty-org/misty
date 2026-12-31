import { useEffect, useState } from "react";
import { Calendar, Check, HelpCircle, MapPin, Trash2, X } from "lucide-react";
import { Badge, Button, ConfirmDeleteDialog, Surface, Text, notify } from "@misty-ui/desktop";
import type { SpaceCalendarEvent } from "@misty/work/spaces/messageTypes";
import { spacesAPI } from "@/features/spaces/api/api";

const dateTimeFmt = new Intl.DateTimeFormat(undefined, {
  weekday: "short",
  month: "short",
  day: "numeric",
  hour: "numeric",
  minute: "2-digit",
});

const timeOnlyFmt = new Intl.DateTimeFormat(undefined, {
  hour: "numeric",
  minute: "2-digit",
});

export function EventCard({
  spaceId,
  event,
  canManage,
}: {
  spaceId: string;
  event: SpaceCalendarEvent;
  canManage: boolean;
}) {
  const [live, setLive] = useState(event);
  const [busy, setBusy] = useState(false);
  const [confirmDelete, setConfirmDelete] = useState(false);

  useEffect(() => {
    setLive(event);
  }, [event]);

  const start = new Date(live.starts_at);
  const end = live.ends_at ? new Date(live.ends_at) : null;
  const sameDay =
    end &&
    start.getFullYear() === end.getFullYear() &&
    start.getMonth() === end.getMonth() &&
    start.getDate() === end.getDate();
  const timeRange = end
    ? `${dateTimeFmt.format(start)} – ${sameDay ? timeOnlyFmt.format(end) : dateTimeFmt.format(end)}`
    : dateTimeFmt.format(start);

  const rsvp = async (status: "going" | "maybe" | "declined") => {
    if (busy) return;
    setBusy(true);
    try {
      const updated = await spacesAPI.rsvpSpaceEvent(spaceId, live.id, status);
      setLive(updated);
      notify({
        message:
          status === "going"
            ? "Marked as going and added to your Calendar."
            : status === "maybe"
              ? "Marked as maybe."
              : "Marked as declined.",
      });
    } catch (error) {
      notify({
        message: error instanceof Error ? error.message : "Could not update your response.",
        tone: "error",
      });
    } finally {
      setBusy(false);
    }
  };

  const remove = async () => {
    setConfirmDelete(false);
    setBusy(true);
    try {
      await spacesAPI.deleteSpaceEvent(spaceId, live.id);
      notify({ message: "Event cancelled." });
    } catch (error) {
      notify({
        message: error instanceof Error ? error.message : "Could not cancel this event.",
        tone: "error",
      });
    } finally {
      setBusy(false);
    }
  };

  return (
    <>
      <Surface
        tone="card"
        radius="md"
        className="mt-1 flex w-full max-w-lg flex-col gap-2.5 border border-edge-faint p-3"
      >
        <div className="flex items-start justify-between gap-2">
          <div className="flex min-w-0 flex-1 items-start gap-2">
            <Calendar className="mt-0.5 shrink-0" aria-hidden="true" />
            <div className="flex min-w-0 flex-1 flex-col gap-0.5">
              <Text size="body" weight="semibold" tone="bright" wrap>
                {live.title}
              </Text>
              <Text size="caption" tone="muted">
                {timeRange}
              </Text>
            </div>
          </div>
          {live.my_status === "going" ? <Badge variant="secondary">In Calendar</Badge> : null}
        </div>

        {live.location ? (
          <div className="flex items-center gap-1.5">
            <MapPin className="shrink-0" aria-hidden="true" />
            <Text size="meta" tone="muted" wrap>
              {live.location}
            </Text>
          </div>
        ) : null}

        {live.description ? (
          <Text size="meta" tone="default" wrap className="whitespace-pre-wrap">
            {live.description}
          </Text>
        ) : null}

        <div className="flex items-center justify-between gap-2 pt-0.5">
          <div className="flex items-center gap-1.5" role="group" aria-label="Event RSVP">
            <Button
              type="button"
              variant={live.my_status === "going" ? "primary" : "secondary"}
              icon={Check}
              disabled={busy}
              aria-pressed={live.my_status === "going"}
              onClick={() => void rsvp("going")}
            >
              {live.going_count > 0 ? `Going (${live.going_count})` : "Going"}
            </Button>
            <Button
              type="button"
              variant={live.my_status === "maybe" ? "secondary" : "quiet"}
              icon={HelpCircle}
              disabled={busy}
              aria-pressed={live.my_status === "maybe"}
              onClick={() => void rsvp("maybe")}
            >
              {live.maybe_count > 0 ? `Maybe (${live.maybe_count})` : "Maybe"}
            </Button>
            <Button
              type="button"
              variant={live.my_status === "declined" ? "secondary" : "quiet"}
              icon={X}
              disabled={busy}
              aria-pressed={live.my_status === "declined"}
              onClick={() => void rsvp("declined")}
            >
              {live.declined_count > 0 ? `Can't go (${live.declined_count})` : "Can't go"}
            </Button>
          </div>
          {canManage ? (
            <Button
              type="button"
              variant="quiet"
              icon={Trash2}
              disabled={busy}
              onClick={() => setConfirmDelete(true)}
            >
              Cancel event
            </Button>
          ) : null}
        </div>
      </Surface>

      <ConfirmDeleteDialog
        open={confirmDelete}
        onOpenChange={setConfirmDelete}
        title={`Cancel ${live.title}?`}
        what="This removes the event card from the channel and removes it from attendees' Calendars."
        confirmLabel="Cancel event"
        onConfirm={() => void remove()}
      />
    </>
  );
}
