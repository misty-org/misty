import { useEffect, useState, type ReactNode } from "react";
import { BookOpen, Check, RotateCcw, X } from "lucide-react";
import {
  Badge,
  Button,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  Field,
  FieldError,
  Input,
  InspectorSection,
  Kbd,
  ListRow,
  OptionSelect,
  PaneLoading,
  SectionHeading,
  Text,
  dayDate,
  formatShortDuration,
  notify,
  type CalendarDueItem,
} from "@misty-ui/desktop";
import type { CalendarChangeRecord } from "@misty/work/calendar/calendarTypes";
import type { OwnerPageRecord } from "@misty/work/pages/pageTypes";
import { errorText } from "@/shared/lib/format";

const dueFormat = new Intl.DateTimeFormat(undefined, {
  weekday: "short",
  month: "short",
  day: "numeric",
});
const changedFormat = new Intl.DateTimeFormat(undefined, {
  month: "short",
  day: "numeric",
  hour: "numeric",
  minute: "2-digit",
});

const shortcuts: ReadonlyArray<{ label: string; keys: string }> = [
  { label: "New item", keys: "C" },
  { label: "Go to today", keys: "T" },
  { label: "Previous or next", keys: "← →" },
  { label: "Day view", keys: "D" },
  { label: "Week view", keys: "W" },
  { label: "Month view", keys: "M" },
  { label: "Search", keys: "/" },
];

export const failed = (reason: unknown) => notify({ message: errorText(reason), tone: "error" });

function PanelScroll(props: { children: ReactNode }) {
  return <div className="flex min-h-0 flex-1 flex-col overflow-y-auto">{props.children}</div>;
}

/** What the panel holds while nothing is open: what needs a look, then the keys to know. */
export function CalendarOverview(props: {
  shortfalls: readonly CalendarDueItem[];
  suggestions: readonly CalendarChangeRecord[];
  changes: readonly CalendarChangeRecord[];
  saving: boolean;
  onOpenDue: (item: CalendarDueItem) => void;
  onAccept: (changeId: string) => Promise<void>;
  onDecline: (changeId: string) => Promise<void>;
  onUndo: (changeId: string) => Promise<void>;
}) {
  const { shortfalls, suggestions, saving } = props;
  const applied = props.changes
    .filter((change) => change.state === "applied" || change.state === "accepted")
    .slice(0, 5);
  return (
    <PanelScroll>
      {shortfalls.length ? (
        <InspectorSection label="What won't fit">
          <SectionHeading strong title="What won't fit" />
          {shortfalls.map((item) => (
            <ListRow
              key={item.id}
              label={item.title}
              description={`Due ${dueFormat.format(dayDate(item.dueDay))}`}
              trailing={
                <Badge tone="amber">
                  {item.shortfallMinutes
                    ? `${formatShortDuration(item.shortfallMinutes)} short`
                    : "Needs free time"}
                </Badge>
              }
              onOpen={() => props.onOpenDue(item)}
            />
          ))}
        </InspectorSection>
      ) : null}
      {suggestions.length ? (
        <InspectorSection label="Bot suggestions">
          <SectionHeading strong title="Bot suggestions" />
          {suggestions.map((change) => (
            <div key={change.id} className="grid gap-2 px-2 pb-2 pt-1">
              <Text size="control" wrap>
                {change.note || "Proposed schedule update"}
              </Text>
              <div className="flex items-center justify-end gap-1">
                <Button
                  variant="quiet"
                  size="sm"
                  icon={X}
                  disabled={saving}
                  onClick={() => void props.onDecline(change.id).catch(failed)}
                >
                  Decline
                </Button>
                <Button
                  variant="secondary"
                  size="sm"
                  icon={Check}
                  disabled={saving}
                  onClick={() => void props.onAccept(change.id).catch(failed)}
                >
                  Accept
                </Button>
              </div>
            </div>
          ))}
        </InspectorSection>
      ) : null}
      {applied.length ? (
        <InspectorSection label="Changed by Bots">
          <SectionHeading strong title="Changed by Bots" />
          {applied.map((change) => (
            <ListRow
              key={change.id}
              label={change.note || "Calendar update"}
              description={changedFormat.format(new Date(change.created_at))}
              trailing={
                <Button
                  variant="quiet"
                  size="sm"
                  icon={RotateCcw}
                  disabled={saving}
                  onClick={() => void props.onUndo(change.id).catch(failed)}
                >
                  Undo
                </Button>
              }
            />
          ))}
        </InspectorSection>
      ) : null}
      <InspectorSection label="Useful shortcuts">
        <SectionHeading strong title="Useful shortcuts" />
        {shortcuts.map((item) => (
          <div key={item.label} className="flex min-h-7 items-center gap-1 px-2">
            <Text size="control" tone="muted" className="min-w-0 flex-1">
              {item.label}
            </Text>
            {item.keys.split(" ").map((key) => (
              <Kbd key={key}>{key}</Kbd>
            ))}
          </div>
        ))}
      </InspectorSection>
    </PanelScroll>
  );
}

/** A private page a Bot attached to a session, read beside it and copied to a Library on request. */
export function CalendarAttachedPage(props: {
  page: OwnerPageRecord | null;
  loading: boolean;
  error: string;
  spaces: readonly { id: string; name: string }[];
  saving: boolean;
  onAddToLibrary: (pageId: string, spaceId: string, name?: string) => Promise<unknown>;
}) {
  const { page, spaces, saving } = props;
  const [publishing, setPublishing] = useState(false);
  const [spaceId, setSpaceId] = useState("");
  const [name, setName] = useState("");
  const [error, setError] = useState("");
  const targetId = spaceId || spaces[0]?.id || "";

  useEffect(() => {
    if (!publishing || !page) return;
    setName(`${page.title}.md`);
    setError("");
  }, [publishing, page]);

  return (
    <PanelScroll>
      {props.loading && !page ? (
        <PaneLoading label="Attached page" inline />
      ) : props.error || !page ? (
        <div className="p-3">
          <FieldError message={props.error || "This page couldn't be found."} />
        </div>
      ) : (
        <div
          role="region"
          aria-label="Attached private page"
          className="flex min-w-0 flex-col gap-3 px-3.5 pb-4 pt-2"
        >
          <Text size="page" weight="semibold" tone="bright" wrap>
            {page.title}
          </Text>
          <div className="flex items-center gap-1.5">
            <Badge
              tone={page.published_artifact_id ? "green" : undefined}
              variant={page.published_artifact_id ? undefined : "outline"}
            >
              {page.published_artifact_id ? "In Library" : "Private page"}
            </Badge>
            {page.taint_outside ? <Badge tone="amber">From outside</Badge> : null}
          </div>
          <Text size="control" wrap className="whitespace-pre-wrap">
            {page.body || "Empty page."}
          </Text>
          {page.sources.length ? (
            <div className="grid gap-1">
              <Text size="caption" weight="medium" tone="muted">
                Sources
              </Text>
              {page.sources.map((source, index) => (
                <Text key={`${source.url}-${index}`} size="caption" tone="muted" wrap>
                  {`${source.title || source.url} (${source.url})`}
                </Text>
              ))}
            </div>
          ) : null}
          {page.not_checked.length ? (
            <div className="grid gap-1">
              <Text size="caption" weight="medium" tone="muted">
                Not checked
              </Text>
              {page.not_checked.map((item, index) => (
                <Text key={index} size="caption" tone="muted" wrap>
                  {item}
                </Text>
              ))}
            </div>
          ) : null}
          <div className="flex justify-end">
            <Button
              variant="secondary"
              icon={BookOpen}
              disabled={saving || spaces.length === 0}
              onClick={() => setPublishing(true)}
            >
              Add to Library
            </Button>
          </div>
        </div>
      )}

      <Dialog open={publishing} onOpenChange={(open) => !saving && setPublishing(open)}>
        <DialogContent size="sm">
          <DialogHeader>
            <DialogTitle>Add private page to Space Library?</DialogTitle>
          </DialogHeader>
          <DialogBody className="grid gap-4">
            <Text as="p" size="body" tone="muted" wrap className="m-0">
              Publishing copies this private page into the chosen Space&apos;s Library so teammates
              in that Space can read it.
            </Text>
            <Field label="Target Space">
              <OptionSelect
                aria-label="Target Space"
                value={targetId}
                disabled={saving}
                onValueChange={setSpaceId}
                options={spaces.map((space) => ({ value: space.id, label: space.name }))}
              />
            </Field>
            <Field label="Library file name">
              <Input
                value={name}
                disabled={saving}
                onChange={(event) => setName(event.target.value)}
              />
            </Field>
            <FieldError message={error} />
          </DialogBody>
          <DialogFooter>
            <Button variant="quiet" disabled={saving} onClick={() => setPublishing(false)}>
              Cancel
            </Button>
            <Button
              variant="primary"
              disabled={saving || !page || !targetId}
              onClick={() => {
                if (!page) return;
                setError("");
                props.onAddToLibrary(page.id, targetId, name.trim() || undefined).then(
                  () => {
                    setPublishing(false);
                    notify({ message: "Added page to Space Library." });
                  },
                  (reason: unknown) => setError(errorText(reason)),
                );
              }}
            >
              Add to Library
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
    </PanelScroll>
  );
}
