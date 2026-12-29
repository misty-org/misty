import { useEffect, useRef, useState, type ReactNode } from "react";
import {
  AlignLeft,
  ArrowRight,
  Bell,
  Check,
  CircleDot,
  Clock,
  Copy,
  Ellipsis,
  ExternalLink,
  FileText,
  Link2,
  ListTodo,
  MoveRight,
  Timer,
  Trash2,
} from "lucide-react";
import {
  Button,
  Checkbox,
  DatePickerMenu,
  DropdownMenu,
  DropdownMenuContent,
  IconButton,
  Input,
  InspectorRow,
  InspectorSection,
  MenuItem,
  MenuRadioGroup,
  MenuRadioItem,
  MenuSeparator,
  MenuTrigger,
  RowTools,
  Popover,
  PopoverContent,
  PopoverTrigger,
  Stepper,
  TagDot,
  Text,
  Textarea,
  TimeField,
  dayLabel,
  formatShortDuration,
  type DayString,
} from "@misty/ui";
import type { CalendarEventRecord, CalendarItemKind } from "@misty/work/calendar/calendar_types";
import { calendarKinds, kindOf } from "./calendar_kinds";
import type { SplitScope } from "./calendar_repeats";
import {
  minutesLong,
  repeatChoiceOf,
  repeatChoices,
  repeatLabel,
  type CalendarItemFields,
} from "./calendar_item_fields";

const draftKinds: ReadonlyArray<{ value: CalendarItemKind; label: string }> = [
  { value: "event", label: "Event" },
  { value: "work_session", label: "Work session" },
  { value: "due_item", label: "Due item" },
];

/** How long typing pauses before what was typed is saved, in milliseconds. */
export const SAVE_AFTER = 600;

/**
 * Text that saves itself: once typing pauses, when it is left, and when the item closes. `live`
 * passes on every letter, for a new item that is drawn while it is written.
 */
function useTyped(value: string, onSave: (next: string) => void, live: boolean) {
  const [typed, setTyped] = useState<string | null>(null);
  const unsaved = useRef<string | null>(null);
  const timer = useRef<ReturnType<typeof setTimeout>>(undefined);
  const latest = useRef({ value, onSave });
  latest.current = { value, onSave };
  const [save] = useState(() => () => {
    clearTimeout(timer.current);
    const next = unsaved.current;
    unsaved.current = null;
    if (next !== null && next !== latest.current.value) latest.current.onSave(next);
  });
  useEffect(() => save, [save]);
  return {
    value: typed ?? value,
    onChange: (event: { target: { value: string } }) => {
      const next = event.target.value;
      setTyped(next);
      if (live) {
        onSave(next);
        return;
      }
      unsaved.current = next;
      clearTimeout(timer.current);
      timer.current = setTimeout(save, SAVE_AFTER);
    },
    onBlur: () => {
      save();
      setTyped(null);
    },
  };
}

export function DateButton(props: {
  label: string;
  value: DayString;
  min?: DayString;
  onChange: (day: DayString) => void;
}) {
  const [open, setOpen] = useState(false);
  return (
    <Popover open={open} onOpenChange={setOpen}>
      <PopoverTrigger asChild>
        <MenuTrigger
          kind="popover"
          size="sm"
          chevron={false}
          label={props.label}
          value={dayLabel(props.value)}
        />
      </PopoverTrigger>
      <PopoverContent kind="flush" align="start" aria-label={props.label}>
        <DatePickerMenu
          required
          label={props.label}
          placeholder="Go to a date…"
          value={props.value}
          min={props.min}
          onChange={(day) => {
            setOpen(false);
            if (day) props.onChange(day);
          }}
        />
      </PopoverContent>
    </Popover>
  );
}

/** What kind of item is open, chosen while it is new, with what can be done to a saved one. */
export function CalendarItemHeader(props: {
  fields: CalendarItemFields;
  record: CalendarEventRecord | null;
  /** Still open from when it was made, saved by now or not. */
  isNew: boolean;
  onChange: (patch: Partial<CalendarItemFields>) => void;
  onToggleComplete: (completed: boolean) => void;
  onDuplicate: () => void;
  onDelete: () => void;
}) {
  const { fields, record } = props;
  const name = draftKinds.find((item) => item.value === fields.kind)?.label ?? "Event";
  const kindMenu = (
    <DropdownMenu>
      <MenuTrigger label="Kind of item" value={name} />
      <DropdownMenuContent align="start" width="sm">
        <MenuRadioGroup
          value={fields.kind}
          onValueChange={(value) => props.onChange({ kind: value as CalendarItemKind })}
        >
          {draftKinds.map((item) => (
            <MenuRadioItem key={item.value} value={item.value} label={item.label} />
          ))}
        </MenuRadioGroup>
      </DropdownMenuContent>
    </DropdownMenu>
  );
  if (!record) return kindMenu;
  return (
    <>
      {props.isNew ? (
        <div className="min-w-0 flex-1">{kindMenu}</div>
      ) : (
        <Text size="control" weight="medium" className="min-w-0 flex-1 pl-1">
          {name}
        </Text>
      )}
      <DropdownMenu>
        <MenuTrigger iconOnly label="Item actions" icon={Ellipsis} />
        <DropdownMenuContent align="end" width="sm">
          {record.kind !== "event" ? (
            <MenuItem
              icon={Check}
              label={record.done_at ? "Mark not complete" : "Mark complete"}
              onSelect={() => props.onToggleComplete(!record.done_at)}
            />
          ) : null}
          <MenuItem icon={Copy} label="Duplicate" onSelect={props.onDuplicate} />
          <MenuSeparator />
          <MenuItem icon={Trash2} danger label="Delete" onSelect={props.onDelete} />
        </DropdownMenuContent>
      </DropdownMenu>
    </>
  );
}

/**
 * A calendar item written where it stands, a new one or a saved one: its title, when it is, what
 * goes with it and which calendar it is on, each edited in place with no form around it. There is
 * nothing to press to save it.
 */
export function CalendarItemEditor(props: {
  fields: CalendarItemFields;
  /** The saved item, or null for a new one that has no title yet. */
  record: CalendarEventRecord | null;
  isNew: boolean;
  reminderMinutes: number;
  pageTitle?: string;
  /** The task this time is for. */
  task?: string;
  onOpenTask: () => void;
  /** What the repeat that is open can be taken out as. Empty when it isn't on the calendar. */
  splits: readonly SplitScope[];
  onSplit: (scope: SplitScope) => void;
  onChange: (patch: Partial<CalendarItemFields>) => void;
  onToggleComplete: (completed: boolean) => void;
  onOpenPage: () => void;
  onOpenLink: (url: string) => void;
  onOpenSettings: () => void;
  /** Enter in a new item's title: it is written, so it closes. */
  onDone: () => void;
}) {
  const { fields, record, onChange } = props;
  const title = useTyped(
    fields.title,
    (next) => {
      // A saved item keeps its title until there is another.
      if (!record || next.trim()) onChange({ title: next });
    },
    !record,
  );
  const link = useTyped(fields.link, (next) => onChange({ link: next }), !record);
  const note = useTyped(fields.note, (next) => onChange({ note: next }), !record);
  const due = fields.kind === "due_item";
  const kind = calendarKinds[kindOf(fields.kind, record?.created_by_kind === "bot")];
  const repeats = Boolean(fields.recurrence.freq);
  /** Escape leaves a field, with what was typed in it kept. */
  const leaveOnEscape = (event: React.KeyboardEvent<HTMLElement>) => {
    if (event.key === "Escape") event.currentTarget.blur();
  };
  const dates: ReactNode = (
    <>
      <DateButton
        label={due ? "Due date" : repeats ? "First day" : "Start date"}
        value={fields.day}
        onChange={(day) => onChange({ day })}
      />
      {!due && fields.allDay ? (
        <>
          <Text tone="muted" className="mx-0.5 inline-flex">
            <ArrowRight aria-label="to" className="size-(--ui-icon-detail)" />
          </Text>
          <DateButton
            label="Last day"
            value={fields.lastDay}
            min={fields.day}
            onChange={(lastDay) => onChange({ lastDay })}
          />
        </>
      ) : null}
    </>
  );
  return (
    <div className="flex min-h-0 flex-1 flex-col overflow-y-auto">
      <InspectorSection>
        <div className="flex min-w-0 items-center gap-2 px-0.5">
          {record && record.kind !== "event" ? (
            <Checkbox
              checked={record.done_at !== null}
              aria-label={record.done_at ? "Mark not complete" : "Mark complete"}
              onCheckedChange={(checked) => props.onToggleComplete(checked === true)}
            />
          ) : null}
          <Input
            variant="title"
            aria-label="Title"
            placeholder={due ? "What is due" : "Title"}
            autoFocus={!record}
            value={title.value}
            onChange={title.onChange}
            onBlur={title.onBlur}
            onKeyDown={(event) => {
              if (event.key === "Enter") {
                event.preventDefault();
                event.currentTarget.blur();
                if (props.isNew && title.value.trim()) props.onDone();
              } else if (event.key === "Escape") {
                event.currentTarget.blur();
                if (props.isNew) props.onDone();
              }
            }}
          />
        </div>
      </InspectorSection>

      <InspectorSection label="When">
        <InspectorRow icon={Clock}>
          {fields.allDay ? (
            dates
          ) : due ? (
            <TimeField label="Due time" value={fields.due} onChange={(due) => onChange({ due })} />
          ) : (
            <>
              <TimeField
                label="Start time"
                value={fields.start}
                onChange={(start) => onChange({ start })}
              />
              <Text tone="muted" className="mx-0.5 inline-flex">
                <ArrowRight aria-label="to" className="size-(--ui-icon-detail)" />
              </Text>
              <TimeField
                label="End time"
                value={fields.end}
                near={fields.start}
                onChange={(end) => onChange({ end })}
              />
              <Text size="meta" tone="muted" className="shrink-0 pl-1.5 tabular-nums">
                {formatShortDuration(minutesLong(fields))}
              </Text>
            </>
          )}
        </InspectorRow>
        {fields.allDay ? null : <InspectorRow>{dates}</InspectorRow>}
        <InspectorRow>
          <Button
            variant="quiet"
            size="sm"
            aria-pressed={fields.allDay}
            onClick={() => onChange({ allDay: !fields.allDay })}
          >
            All-day
          </Button>
          {due && !repeats ? null : (
            <DropdownMenu>
              <MenuTrigger
                size="sm"
                chevron={false}
                label="Repeat"
                value={repeatLabel(fields.recurrence)}
              />
              <DropdownMenuContent align="start" width="md">
                <MenuRadioGroup
                  value={repeatChoiceOf(fields.recurrence)}
                  onValueChange={(id) => {
                    const choice = repeatChoices.find((item) => item.id === id);
                    if (choice) onChange({ recurrence: choice.recurrence });
                  }}
                >
                  {repeatChoices.map((item) => (
                    <MenuRadioItem key={item.id} value={item.id} label={item.label} />
                  ))}
                </MenuRadioGroup>
              </DropdownMenuContent>
            </DropdownMenu>
          )}
        </InspectorRow>
        {record && repeats ? (
          <InspectorRow>
            {props.splits.length ? (
              <DropdownMenu>
                <MenuTrigger size="sm" label="Changes apply to" value="Changes every repeat" />
                <DropdownMenuContent align="start" width="md">
                  {props.splits.map((scope) => (
                    <MenuItem
                      key={scope}
                      label={
                        scope === "one" ? "Change only this one" : "Change this and later ones"
                      }
                      onSelect={() => props.onSplit(scope)}
                    />
                  ))}
                </DropdownMenuContent>
              </DropdownMenu>
            ) : (
              <Text size="caption" tone="muted" className="px-1.5" wrap>
                Changes apply to every repeat.
              </Text>
            )}
          </InspectorRow>
        ) : null}
      </InspectorSection>

      <InspectorSection label="Details">
        {due ? (
          <InspectorRow icon={Timer}>
            <Stepper
              label="Estimated work"
              value={fields.estimatedMinutes}
              min={15}
              max={600}
              step={15}
              size="sm"
              formatValue={formatShortDuration}
              onChange={(estimatedMinutes) => onChange({ estimatedMinutes })}
            />
          </InspectorRow>
        ) : null}
        <InspectorRow icon={Link2}>
          <div className="flex min-w-0 flex-1 items-center">
            <Input
              variant="quiet"
              aria-label="Link"
              placeholder="Link"
              spellCheck={false}
              value={link.value}
              onChange={link.onChange}
              onBlur={link.onBlur}
              onKeyDown={(event) => {
                if (event.key === "Enter") event.currentTarget.blur();
                else leaveOnEscape(event);
              }}
            />
            {/^https?:\/\//i.test(fields.link) ? (
              <RowTools>
                <IconButton label="Open link" onClick={() => props.onOpenLink(fields.link)}>
                  <ExternalLink />
                </IconButton>
              </RowTools>
            ) : null}
          </div>
        </InspectorRow>
        {props.task ? (
          <InspectorRow icon={ListTodo}>
            <Button variant="quiet" size="sm" onClick={props.onOpenTask}>
              {props.task}
            </Button>
          </InspectorRow>
        ) : null}
        {record?.attached_page_id ? (
          <InspectorRow icon={FileText}>
            <Button variant="quiet" size="sm" onClick={props.onOpenPage}>
              {props.pageTitle || "Attached page"}
            </Button>
          </InspectorRow>
        ) : null}
        <InspectorRow icon={AlignLeft}>
          <Textarea
            variant="quiet"
            aria-label="Note"
            placeholder="Note"
            rows={1}
            value={note.value}
            onChange={note.onChange}
            onBlur={note.onBlur}
            onKeyDown={leaveOnEscape}
          />
        </InspectorRow>
      </InspectorSection>

      <InspectorSection label="Calendar">
        <InspectorRow icon={<TagDot shape="square" color={kind.color} label={kind.label} />}>
          <Text size="control" className="px-1.5">
            {kind.label}
          </Text>
        </InspectorRow>
        {record?.created_by_kind === "bot" ? (
          <InspectorRow icon={CircleDot}>
            <Text size="control" tone="muted" className="px-1.5">
              {`Planned by ${record.created_by_bot_id || "a Bot"}`}
            </Text>
          </InspectorRow>
        ) : null}
        {record?.moved_note ? (
          <InspectorRow icon={MoveRight}>
            <Text size="control" tone="muted" className="px-1.5" wrap>
              {record.moved_note}
            </Text>
          </InspectorRow>
        ) : null}
        {due ? null : (
          <InspectorRow icon={Bell}>
            <Button variant="quiet" size="sm" onClick={props.onOpenSettings}>
              {props.reminderMinutes > 0
                ? `Remind ${formatShortDuration(props.reminderMinutes)} before`
                : "No reminder"}
            </Button>
          </InspectorRow>
        )}
      </InspectorSection>
    </div>
  );
}
