import type { CalendarEventRecord } from "@misty/core/calendar/calendarTypes";
import {
  Badge,
  BottomSheet,
  Button,
  ButtonPair,
  GroupRow,
  Notice,
  RowGroup,
  SwitchRow,
  Text,
} from "@misty-ui/mobile";
import { ArrowRightLeft, ExternalLink, FileText } from "lucide-react-native";
import { useState } from "react";
import { View } from "react-native";
import { useDoing } from "@/state/asked";
import { useBots } from "@/state/botStore";
import { useCalendar } from "@/state/calendarStore";
import { openWebLink } from "@/state/webLink";
import { useCalendarTimezone } from "./dayPlan";
import { kindWords, repeatWords, whenWords } from "./words";

/** One calendar item: what it says, and what can be done with it. */
export function ItemSheet({
  open,
  event,
  onClose,
  onEdit,
  onMove,
  onPage,
  onTrashed,
}: {
  open: boolean;
  event?: CalendarEventRecord;
  onClose: () => void;
  onEdit: () => void;
  onMove: () => void;
  onPage: (pageId: string) => void;
  onTrashed: (event: CalendarEventRecord) => void;
}) {
  const timezone = useCalendarTimezone();
  const { toggleSessionDone, trashEvent, pagesById } = useCalendar();
  const bot = useBots((state) => state.bots.find((item) => item.id === event?.created_by_bot_id));
  const { doing, problem, setProblem, run } = useDoing();
  const [wasOpen, setWasOpen] = useState(open);
  if (open !== wasOpen) {
    setWasOpen(open);
    if (open) setProblem(undefined);
  }
  if (!event) return null;
  const { freq } = event.recurrence;
  return (
    <BottomSheet
      open={open}
      onClose={onClose}
      title={event.title}
      footer={
        <ButtonPair className="px-3 pt-2">
          <Button
            size="lg"
            variant="quiet"
            label="Trash"
            busy={doing === "trash"}
            disabled={Boolean(doing)}
            onPress={() =>
              void run("trash", async () => {
                await trashEvent(event.id);
                onTrashed(event);
                onClose();
              })
            }
          />
          <Button
            size="lg"
            variant="secondary"
            label="Edit"
            disabled={Boolean(doing)}
            onPress={onEdit}
          />
        </ButtonPair>
      }
    >
      <View className="gap-3 pb-2">
        {problem ? <Notice tone="error" message={problem} className="mx-3" /> : null}
        <View className="gap-1.5 px-4">
          <View className="flex-row flex-wrap items-center gap-1.5">
            <Badge label={kindWords[event.kind]} />
            {event.moved_note ? <Badge label={event.moved_note} tone="amber" /> : null}
          </View>
          <Text size="meta" tone="muted">
            {[whenWords(event, timezone), freq && repeatWords[freq]].filter(Boolean).join(". ")}
          </Text>
          {event.created_by_kind === "bot" ? (
            <Text size="meta" tone="muted">{`Added by ${bot?.name ?? "a Bot"}`}</Text>
          ) : null}
          {event.unscheduled_reason ? (
            <Text size="meta" tone="waiting">
              {event.unscheduled_reason}
            </Text>
          ) : null}
          {event.note ? <Text selectable>{event.note}</Text> : null}
        </View>
        <RowGroup>
          {event.kind === "event" ? null : (
            <SwitchRow
              label="Done"
              on={event.done_at !== null}
              disabled={Boolean(doing)}
              onChange={(done) => void run("done", () => toggleSessionDone(event.id, done))}
            />
          )}
          {event.kind === "work_session" && !event.done_at ? (
            <GroupRow icon={ArrowRightLeft} label="Move to a free time" onPress={onMove} />
          ) : null}
          {event.attached_page_id ? (
            <GroupRow
              icon={FileText}
              label="View attached page"
              line={pagesById[event.attached_page_id]?.title}
              onPress={() => onPage(event.attached_page_id)}
            />
          ) : null}
          {event.link ? (
            <GroupRow
              icon={ExternalLink}
              label="Open the link"
              line={event.source_site || event.link}
              lines={1}
              onPress={() => void run("link", () => openWebLink(event.link))}
            />
          ) : null}
        </RowGroup>
      </View>
    </BottomSheet>
  );
}
