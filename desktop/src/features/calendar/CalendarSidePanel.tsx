import { useEffect, useState } from "react";
import { BookOpen, Check, FileText, Pencil, RotateCcw, Trash2, X } from "lucide-react";
import {
  Badge,
  Button,
  Checkbox,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  EmptyState,
  Field,
  FieldError,
  Input,
  ListRow,
  OptionSelect,
  PaneLoading,
  RowGroupSection,
  RowGroupStack,
  Surface,
  Text,
  notify,
} from "@misty/ui";
import type {
  CalendarChangeRecord,
  CalendarEventRecord,
} from "@misty/work/calendar/calendar_types";
import type { OwnerPageRecord } from "@misty/work/pages/page_types";
import type { SelectedCalendarItem } from "./calendar_store";
import { errorText } from "@/shared/lib/format";

export interface CalendarSidePanelProps {
  selectedItem: SelectedCalendarItem | null;
  events: readonly CalendarEventRecord[];
  suggestions: readonly CalendarChangeRecord[];
  changes: readonly CalendarChangeRecord[];
  selectedPage: OwnerPageRecord | null;
  pageLoading: boolean;
  pageError: string;
  spaces: readonly { id: string; name: string }[];
  saving: boolean;
  onEditEvent: (event: CalendarEventRecord) => void;
  onToggleComplete: (eventId: string, completed: boolean) => Promise<void>;
  onTrashEvent: (eventId: string) => Promise<void>;
  onOpenPage: (pageId: string) => Promise<void>;
  onClosePage: () => void;
  onAddPageToLibrary: (pageId: string, spaceId: string, name?: string) => Promise<void>;
  onAcceptSuggestion: (changeId: string) => Promise<void>;
  onDeclineSuggestion: (changeId: string) => Promise<void>;
  onUndoChange: (changeId: string) => Promise<void>;
}

export function CalendarSidePanel(props: CalendarSidePanelProps) {
  const {
    selectedItem,
    events,
    suggestions,
    changes,
    selectedPage,
    pageLoading,
    pageError,
    spaces,
    saving,
  } = props;

  const [publishOpen, setPublishOpen] = useState(false);
  const [targetSpaceId, setTargetSpaceId] = useState(spaces[0]?.id ?? "");
  const [artifactName, setArtifactName] = useState("");
  const [actionError, setActionError] = useState("");

  useEffect(() => {
    if (!targetSpaceId && spaces[0]?.id) setTargetSpaceId(spaces[0].id);
  }, [targetSpaceId, spaces]);

  useEffect(() => {
    if (publishOpen && selectedPage) {
      setArtifactName(`${selectedPage.title}.md`);
      setActionError("");
    }
  }, [publishOpen, selectedPage]);

  const selectedEvent =
    selectedItem?.kind === "event"
      ? (events.find((item) => item.id === selectedItem.eventId) ?? null)
      : null;

  const appliedBotChanges = changes.filter(
    (change) => change.state === "applied" || change.state === "accepted",
  );

  const runAction = async (fn: () => Promise<void>) => {
    setActionError("");
    try {
      await fn();
    } catch (reason) {
      const msg = errorText(reason);
      setActionError(msg);
      notify({ message: msg, tone: "error" });
    }
  };

  return (
    <div className="flex h-full min-h-0 flex-col overflow-y-auto p-3 misty-scrollbar-stable">
      <RowGroupStack>
        <FieldError message={actionError} />

        {selectedItem?.kind === "assigned_task" ? (
          <Surface tone="card" edge="hairline" radius="xl" className="grid gap-2 p-3">
            <div className="flex items-center justify-between gap-2">
              <Text size="control" weight="semibold" tone="bright" wrap>
                {selectedItem.task.title}
              </Text>
              <Badge variant="outline">Read-only</Badge>
            </div>
            <Text size="meta" tone="muted">
              {`${selectedItem.task.spaceName}, due ${selectedItem.task.dueDate.slice(0, 10)}`}
            </Text>
            <Text as="p" size="caption" tone="muted" wrap className="m-0">
              Assigned Space tasks appear on your private calendar automatically. Edit them from
              Tasks.
            </Text>
          </Surface>
        ) : selectedEvent ? (
          <Surface tone="card" edge="hairline" radius="xl" className="grid gap-3 p-3">
            <div className="flex items-start justify-between gap-2">
              <div className="grid min-w-0 gap-1">
                <Text size="control" weight="semibold" tone="bright" wrap>
                  {selectedEvent.title}
                </Text>
                <div className="flex items-center gap-1.5">
                  <Badge tone="blue">{selectedEvent.kind.replace("_", " ")}</Badge>
                  {selectedEvent.moved_note ? (
                    <Badge tone="amber">{selectedEvent.moved_note}</Badge>
                  ) : null}
                </div>
              </div>
              {selectedEvent.kind !== "event" ? (
                <Checkbox
                  checked={selectedEvent.done_at !== null}
                  aria-label={`Mark ${selectedEvent.title} complete`}
                  disabled={saving}
                  onCheckedChange={(checked) =>
                    void runAction(() => props.onToggleComplete(selectedEvent.id, checked === true))
                  }
                />
              ) : null}
            </div>

            {selectedEvent.note ? (
              <Text as="p" size="meta" tone="muted" wrap className="m-0">
                {selectedEvent.note}
              </Text>
            ) : null}

            {selectedEvent.attached_page_id ? (
              <Button
                variant="secondary"
                icon={FileText}
                onClick={() => void props.onOpenPage(selectedEvent.attached_page_id)}
              >
                View attached page
              </Button>
            ) : null}

            <div className="flex items-center justify-between gap-2">
              <Button
                variant="quiet"
                icon={Trash2}
                disabled={saving}
                onClick={() => void runAction(() => props.onTrashEvent(selectedEvent.id))}
              >
                Trash
              </Button>
              <Button
                variant="secondary"
                icon={Pencil}
                disabled={saving}
                onClick={() => props.onEditEvent(selectedEvent)}
              >
                Edit
              </Button>
            </div>
          </Surface>
        ) : (
          <EmptyState
            inline
            title="Select a calendar item"
            line="Click an event, due item, or work session to inspect or edit it."
          />
        )}

        {pageLoading ? (
          <PaneLoading label="Attached page" inline />
        ) : pageError ? (
          <FieldError message={pageError} />
        ) : selectedPage ? (
          <Surface
            tone="card"
            edge="hairline"
            radius="xl"
            role="region"
            aria-label="Attached private page"
            className="grid gap-3 p-3"
          >
            <div className="flex items-start justify-between gap-2">
              <div className="grid min-w-0 gap-1">
                <Text size="control" weight="semibold" tone="bright" wrap>
                  {selectedPage.title}
                </Text>
                <div className="flex items-center gap-1.5">
                  <Badge
                    tone={selectedPage.published_artifact_id ? "green" : undefined}
                    variant={selectedPage.published_artifact_id ? undefined : "outline"}
                  >
                    {selectedPage.published_artifact_id ? "In Library" : "Private page"}
                  </Badge>
                  {selectedPage.taint_outside ? <Badge tone="amber">From outside</Badge> : null}
                </div>
              </div>
              <Button variant="quiet" size="sm" onClick={props.onClosePage}>
                Close
              </Button>
            </div>

            <Text as="p" size="meta" tone="default" wrap className="m-0 whitespace-pre-wrap">
              {selectedPage.body || "Empty page."}
            </Text>

            {selectedPage.sources.length > 0 ? (
              <div className="grid gap-1">
                <Text size="caption" weight="medium" tone="muted">
                  Sources
                </Text>
                {selectedPage.sources.map((src, idx) => (
                  <Text key={`${src.url}-${idx}`} size="caption" tone="muted" wrap>
                    {`${src.title || src.url} (${src.url})`}
                  </Text>
                ))}
              </div>
            ) : null}

            {selectedPage.not_checked.length > 0 ? (
              <div className="grid gap-1">
                <Text size="caption" weight="medium" tone="muted">
                  Not checked
                </Text>
                {selectedPage.not_checked.map((item, idx) => (
                  <Text key={idx} size="caption" tone="muted" wrap>
                    {item}
                  </Text>
                ))}
              </div>
            ) : null}

            <div className="flex justify-end">
              <Button
                variant="primary"
                icon={BookOpen}
                disabled={saving || spaces.length === 0}
                onClick={() => setPublishOpen(true)}
              >
                Add to Library
              </Button>
            </div>
          </Surface>
        ) : null}

        <RowGroupSection
          title="Bot suggestions"
          count={suggestions.length}
          description="Review schedule changes proposed by your Bots."
        >
          {suggestions.length === 0 ? (
            <ListRow label="No pending suggestions" />
          ) : (
            suggestions.map((suggestion) => (
              <Surface key={suggestion.id} tone="card" radius="lg" className="grid gap-2 p-2.5">
                <Text size="control" weight="medium" tone="bright" wrap>
                  {suggestion.note || "Proposed schedule update"}
                </Text>
                <Text size="caption" tone="muted">
                  {`${suggestion.after.length} item${suggestion.after.length === 1 ? "" : "s"}`}
                </Text>
                <div className="flex items-center justify-between gap-2">
                  <Button
                    variant="quiet"
                    size="sm"
                    icon={X}
                    disabled={saving}
                    onClick={() => void runAction(() => props.onDeclineSuggestion(suggestion.id))}
                  >
                    Decline
                  </Button>
                  <Button
                    variant="primary"
                    size="sm"
                    icon={Check}
                    disabled={saving}
                    onClick={() => void runAction(() => props.onAcceptSuggestion(suggestion.id))}
                  >
                    Accept
                  </Button>
                </div>
              </Surface>
            ))
          )}
        </RowGroupSection>

        <RowGroupSection
          title="Bot change history"
          count={appliedBotChanges.length}
          description="Undo any recent change applied to your calendar."
        >
          {appliedBotChanges.length === 0 ? (
            <ListRow label="No recent Bot changes" />
          ) : (
            appliedBotChanges.map((change) => (
              <ListRow
                key={change.id}
                label={change.note || "Calendar update"}
                description={new Date(change.created_at).toLocaleString()}
                trailing={
                  <Button
                    variant="secondary"
                    size="sm"
                    icon={RotateCcw}
                    disabled={saving}
                    onClick={() => void runAction(() => props.onUndoChange(change.id))}
                  >
                    Undo
                  </Button>
                }
              />
            ))
          )}
        </RowGroupSection>
      </RowGroupStack>

      <Dialog open={publishOpen} onOpenChange={(open) => !saving && setPublishOpen(open)}>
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
                value={targetSpaceId}
                disabled={saving}
                onValueChange={setTargetSpaceId}
                options={spaces.map((space) => ({ value: space.id, label: space.name }))}
              />
            </Field>
            <Field label="Library file name">
              <Input
                value={artifactName}
                disabled={saving}
                onChange={(event) => setArtifactName(event.target.value)}
              />
            </Field>
            <FieldError message={actionError} />
          </DialogBody>
          <DialogFooter>
            <Button variant="quiet" disabled={saving} onClick={() => setPublishOpen(false)}>
              Cancel
            </Button>
            <Button
              variant="primary"
              disabled={saving || !selectedPage || !targetSpaceId}
              onClick={() => {
                if (!selectedPage) return;
                void runAction(async () => {
                  await props.onAddPageToLibrary(
                    selectedPage.id,
                    targetSpaceId,
                    artifactName.trim() || undefined,
                  );
                  setPublishOpen(false);
                  notify({ message: "Added page to Space Library." });
                });
              }}
            >
              Add to Library
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
    </div>
  );
}
