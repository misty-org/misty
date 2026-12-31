import { useState } from "react";
import { AppWindow, CornerDownRight, MessageSquare, X } from "lucide-react";
import {
  ApprovalCard,
  Button,
  ComposerStatusRow,
  Disclosure,
  FaceStack,
  IconButton,
  Text,
} from "@misty-ui/desktop";
import {
  saidOf,
  waitingMessages,
  type SharedBuildDoes,
  type SharedBuildTogether,
} from "@misty/work/spaces/sharedBuildWork";
import { SharedFace } from "./SharedFaces";
import { showSharedPreview } from "./sharedBuildWorkStore";

type Act = (does: SharedBuildDoes) => Promise<boolean>;

/** The faces of those who look at the chat now. */
export function SharedBuildFaces({ together }: { together?: SharedBuildTogether }) {
  const here = together?.people.filter((person) => person.here) ?? [];
  if (!together || !here.length) return null;
  return (
    <FaceStack
      people={here.map((person) => ({
        id: person.user_id,
        name: person.name,
        face: <SharedFace spaceId={together.space_id} userId={person.user_id} size="sm" />,
      }))}
      label={`${here.length} here`}
    />
  );
}

/** Opens what runs in the chat's own computer, through a door that only this person's Misty has. */
export function SharedBuildPreviews({ together }: { together?: SharedBuildTogether }) {
  const [opening, setOpening] = useState("");
  const running = together?.previews.filter((preview) => preview.state === "running") ?? [];
  if (!together) return null;
  return running.map((preview) => (
    <Button
      key={preview.id}
      size="sm"
      variant="quiet"
      icon={AppWindow}
      disabled={opening === preview.id}
      onClick={() => {
        setOpening(preview.id);
        void showSharedPreview(together.session_id, preview.id).finally(() => setOpening(""));
      }}
    >
      Open {preview.label}
    </Button>
  ));
}

/** Commands inside the chat's own computer that wait for a yes. The first answer counts, whoever gives it. */
export function SharedBuildQuestions({
  together,
  act,
}: {
  together?: SharedBuildTogether;
  act: Act;
}) {
  const [answered, setAnswered] = useState<ReadonlySet<string>>(new Set());
  if (!together || together.level !== "work") return null;
  const answer = async (question: string, allows: boolean) => {
    setAnswered((before) => new Set(before).add(question));
    if (await act({ kind: "answer", question, allows })) return;
    setAnswered((before) => new Set([...before].filter((id) => id !== question)));
  };
  return together.questions
    .filter(({ id }) => !answered.has(id))
    .map((question) => (
      <ApprovalCard
        key={question.id}
        kind="command"
        title={question.summary || "Run a command in this chat’s computer"}
        prompt={question.details || question.summary}
        actions={
          <>
            <Button size="sm" variant="quiet" onClick={() => void answer(question.id, false)}>
              Don’t allow
            </Button>
            <Button size="sm" variant="primary" onClick={() => void answer(question.id, true)}>
              Allow once
            </Button>
          </>
        }
      />
    ));
}

/** Messages that wait for the owner's computer or for the turn before them. */
export function SharedBuildWaiting({
  together,
  known,
  userId,
  act,
}: {
  together: SharedBuildTogether | undefined;
  /** Turns the chat already shows, so their message isn't waiting any more. */
  known: ReadonlySet<string>;
  userId: string;
  act: Act;
}) {
  const waiting = waitingMessages(together, known);
  if (!together || !waiting.length) return null;
  return waiting.map((action) => (
    <ComposerStatusRow
      key={action.id}
      face={<SharedFace spaceId={together.space_id} userId={action.user_id} size="glyph" />}
      label={action.kind === "steer" ? "Steering" : "Queued"}
      actions={
        action.user_id === userId && action.kind === "message" ? (
          <IconButton
            label="Take this message back"
            onClick={() => void act({ kind: "unqueue", action: action.id })}
          >
            <X />
          </IconButton>
        ) : undefined
      }
    >
      {action.text}
    </ComposerStatusRow>
  ));
}

/** Who did what in the chat, newest first, for its owner and for everyone in it. */
export function SharedBuildHistory({
  together,
  userId,
}: {
  together?: SharedBuildTogether;
  userId: string;
}) {
  if (!together?.actions.length) return null;
  return (
    <Disclosure kind="row" title="Who did what">
      <ul className="m-0 flex max-h-60 list-none flex-col gap-1.5 overflow-y-auto px-3 py-1">
        {[...together.actions].reverse().map((action) => (
          <li key={action.id} className="flex min-w-0 items-start gap-2">
            <Text bare tone="muted" className="mt-0.5 shrink-0">
              {action.kind === "message" ? (
                <MessageSquare aria-hidden="true" />
              ) : (
                <CornerDownRight aria-hidden="true" />
              )}
            </Text>
            <Text size="meta" tone="muted" wrap className="flex-1">
              {action.user_id === userId ? "You" : action.name} {saidOf(action)}
              {action.text
                ? `: ${action.text.length > 160 ? `${action.text.slice(0, 160)}…` : action.text}`
                : ""}
            </Text>
            {action.created_at ? (
              <Text size="caption" tone="muted" className="shrink-0 tabular-nums">
                {new Date(action.created_at).toLocaleTimeString([], {
                  hour: "numeric",
                  minute: "2-digit",
                })}
              </Text>
            ) : null}
          </li>
        ))}
      </ul>
    </Disclosure>
  );
}
