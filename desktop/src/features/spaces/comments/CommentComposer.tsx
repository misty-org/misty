import { useEffect, useMemo, useRef, useState } from "react";
import { X } from "lucide-react";
import {
  Badge,
  Button,
  IconButton,
  OverflowFadeText,
  SuggestionItem,
  SuggestionPopup,
  Text,
  Textarea,
} from "@misty-ui/desktop";
import { TaskPersonFace, useTaskPeople } from "@/features/spaces/tasks/TaskFace";
import {
  describeAnchor,
  extractMentionQuery,
  findMentionUserIds,
  insertCommentMention,
  type ArtifactCommentAnchor,
} from "./artifactCommentsApi";

export function CommentComposer({
  spaceId,
  placeholder,
  submitLabel,
  autoFocus = false,
  rows = 2,
  busy = false,
  anchor,
  onClearAnchor,
  onCancel,
  onSubmit,
}: {
  spaceId: string;
  placeholder: string;
  submitLabel: string;
  autoFocus?: boolean;
  rows?: number;
  busy?: boolean;
  anchor?: ArtifactCommentAnchor | null;
  onClearAnchor?(): void;
  onCancel?(): void;
  onSubmit(body: string, mentions: string[]): Promise<void> | void;
}) {
  const people = useTaskPeople(spaceId);
  const [text, setText] = useState("");
  const [caret, setCaret] = useState(0);
  const [selectedIndex, setSelectedIndex] = useState(0);
  const fieldRef = useRef<HTMLTextAreaElement>(null);

  const query = useMemo(() => extractMentionQuery(text, caret), [text, caret]);
  const asked = query?.query.toLowerCase() ?? "";
  const offered = useMemo(() => {
    if (!query) return [];
    return people.members
      .filter((member) => !asked || member.name.toLowerCase().includes(asked))
      .slice(0, 6);
  }, [asked, people.members, query]);

  useEffect(() => {
    setSelectedIndex(0);
  }, [asked]);

  const applyMention = (handle: string) => {
    if (!query) return;
    const next = insertCommentMention(text, query.start, caret, handle);
    setText(next.text);
    setCaret(next.caret);
    requestAnimationFrame(() => {
      fieldRef.current?.focus();
      fieldRef.current?.setSelectionRange(next.caret, next.caret);
    });
  };

  const handleSubmit = async () => {
    const trimmed = text.trim();
    if (!trimmed || busy) return;
    const mentions = findMentionUserIds(trimmed, people.members);
    await onSubmit(trimmed, mentions);
    setText("");
    setCaret(0);
  };

  const anchorLabel = anchor ? describeAnchor(anchor) : "";

  return (
    <div className="relative flex flex-col gap-1.5">
      {anchorLabel ? (
        <div className="flex items-center gap-1.5">
          <Badge tone="blue" className="max-w-full">
            <OverflowFadeText full>{anchorLabel}</OverflowFadeText>
          </Badge>
          {onClearAnchor ? (
            <IconButton size="sm" label="Clear comment anchor" onClick={onClearAnchor}>
              <X />
            </IconButton>
          ) : null}
        </div>
      ) : null}

      {offered.length ? (
        <SuggestionPopup aria-label="Mention a collaborator">
          {offered.map((member, index) => (
            <SuggestionItem
              key={member.user_id}
              icon={<TaskPersonFace userId={member.user_id} people={people} size="xs" />}
              label={member.name}
              detail={`@${member.name}`}
              selected={index === selectedIndex}
              onPointerMove={() => setSelectedIndex(index)}
              onClick={() => applyMention(member.name)}
            />
          ))}
        </SuggestionPopup>
      ) : null}

      <Textarea
        ref={fieldRef}
        autoFocus={autoFocus}
        rows={rows}
        disabled={busy}
        aria-label={placeholder}
        placeholder={placeholder}
        value={text}
        onChange={(event) => {
          setText(event.target.value);
          setCaret(event.target.selectionStart);
        }}
        onSelect={(event) => setCaret(event.currentTarget.selectionStart)}
        onKeyDown={(event) => {
          if (event.nativeEvent.isComposing) return;
          if (offered.length) {
            const step = event.key === "ArrowDown" ? 1 : event.key === "ArrowUp" ? -1 : 0;
            if (step) {
              event.preventDefault();
              setSelectedIndex((prev) => (prev + step + offered.length) % offered.length);
              return;
            }
            if (event.key === "Enter" || event.key === "Tab") {
              event.preventDefault();
              const chosen = offered[selectedIndex] ?? offered[0];
              if (chosen) applyMention(chosen.name);
              return;
            }
          }
          if (event.key === "Enter" && !event.shiftKey) {
            event.preventDefault();
            void handleSubmit();
            return;
          }
          if (event.key === "Escape" && onCancel) {
            event.preventDefault();
            event.stopPropagation();
            onCancel();
          }
        }}
      />

      {text.trim() || onCancel ? (
        <div className="flex items-center justify-between gap-2">
          <Text size="caption" tone="muted">
            Type @ to mention
          </Text>
          <div className="flex items-center gap-1.5">
            {onCancel ? (
              <Button size="sm" variant="quiet" disabled={busy} onClick={onCancel}>
                Cancel
              </Button>
            ) : null}
            <Button
              size="sm"
              variant="primary"
              disabled={busy || !text.trim()}
              onClick={() => void handleSubmit()}
            >
              {submitLabel}
            </Button>
          </div>
        </div>
      ) : null}
    </div>
  );
}
