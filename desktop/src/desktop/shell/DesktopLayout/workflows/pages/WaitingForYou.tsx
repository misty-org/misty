import { useState } from "react";
import { ExternalLink, MessageCircle, Play, Trash2, X } from "lucide-react";
import {
  Button,
  Field,
  IconButton,
  ListRow,
  notify,
  RowGroupSection,
  RowTools,
  Surface,
  Switch,
  Text,
  Textarea,
} from "@misty-ui/desktop";
import type { MissedKey, MissedStart, ReplyDraft } from "@misty/work/build/triggers";
import { openExternalLink } from "@/shared/platform/openExternalLink";
import { ApprovalCard } from "@/desktop/shell/DesktopLayout/workflows/ApprovalCard";
import { atText } from "@/desktop/shell/DesktopLayout/workflows/runWords";
import { openChat } from "@/desktop/shell/DesktopLayout/workflows/workflowPaths";
import { askHost, attempt } from "@/desktop/shell/DesktopLayout/workflows/workflowHost";
import { useList } from "@/desktop/shell/DesktopLayout/workflows/workflowLists";

const keyOf = ({ workflowId, block, key }: MissedStart): MissedKey => ({ workflowId, block, key });

function missedText({ kind, title, times, at, until }: MissedStart): string {
  if (kind === "schedule")
    return times && times > 1
      ? `${times} set times, the last one ${atText(at)}`
      : `Its set time, ${atText(at)}`;
  if (until) return `Anything in Slack from ${atText(at)} to ${atText(until)}`;
  return `${title}, ${atText(at)}`;
}

/** What passed while the computer was off, and starts that never worked. Only the person runs them. */
function Missed() {
  const missed = useList("missed").items ?? [];
  if (!missed.length) return null;
  const dismiss = async (all: readonly MissedStart[]) => {
    const events = all.map(keyOf);
    await attempt(async () => {
      await askHost("missed.dismiss", { events });
      notify({
        message: events.length === 1 ? "Dismissed" : `Dismissed ${events.length}`,
        action: {
          label: "Undo",
          onSelect: () => void attempt(() => askHost("missed.restore", { events })),
        },
      });
    });
  };
  return (
    <RowGroupSection
      title="Missed"
      count={missed.length}
      action={{ label: "Dismiss all", showLabel: true, onSelect: () => void dismiss(missed) }}
    >
      {missed.map((each) => (
        <ListRow
          key={`${each.workflowId}:${each.block}:${each.key}`}
          label={`${each.workflowName}: ${missedText(each)}`}
          description={each.why ?? undefined}
          trailing={
            <span className="flex items-center gap-1">
              {each.url ? (
                <IconButton
                  label="Open where it happened"
                  onClick={() => void openExternalLink(each.url!)}
                >
                  <ExternalLink />
                </IconButton>
              ) : null}
              {each.canRun ? (
                <IconButton
                  label="Run it now"
                  onClick={() =>
                    void attempt(() => askHost("missed.run", { events: [keyOf(each)] }))
                  }
                >
                  <Play />
                </IconButton>
              ) : null}
              <IconButton label="Dismiss" onClick={() => void dismiss([each])}>
                <X />
              </IconButton>
            </span>
          }
        />
      ))}
    </RowGroupSection>
  );
}

/** An answer to read, change and send. Nothing is posted until the person does. */
function DraftCard({ draft }: { draft: ReplyDraft }) {
  const places = useList("places").items ?? [];
  const [text, setText] = useState(draft.text);
  const [busy, setBusy] = useState(false);
  const place = places.find((each) => each.account === draft.account && each.place === draft.place);
  const send = async () => {
    setBusy(true);
    await attempt(() => askHost("draft.send", { id: draft.id, text }));
    setBusy(false);
  };
  const drop = () =>
    attempt(async () => {
      await askHost("draft.drop", { id: draft.id });
      notify({
        message: "Answer discarded",
        action: {
          label: "Undo",
          onSelect: () => void attempt(() => askHost("draft.restore", { id: draft.id })),
        },
      });
    });
  return (
    <Surface tone="card" edge="hairline" radius="lg" className="flex flex-col gap-3 p-3">
      <div className="flex items-start gap-2">
        <div className="flex min-w-0 flex-1 flex-col">
          <Text size="control" wrap>
            {draft.title}
          </Text>
          <Text size="meta" tone="muted">
            For {draft.placeName ?? draft.place}, {atText(draft.at)}
          </Text>
        </div>
        <RowTools>
          {draft.url ? (
            <IconButton
              label="Open where it was asked"
              onClick={() => void openExternalLink(draft.url!)}
            >
              <ExternalLink />
            </IconButton>
          ) : null}
          <IconButton label="Open the chat" onClick={() => openChat(draft.chat)}>
            <MessageCircle />
          </IconButton>
        </RowTools>
      </div>
      {draft.why ? (
        <Text size="meta" tone="danger" wrap>
          {draft.why}
        </Text>
      ) : null}
      <Textarea
        aria-label="Answer"
        rows={4}
        value={text}
        onChange={(event) => setText(event.target.value)}
      />
      {place ? (
        <Field label={`Reply by itself in ${place.name} from now on`} layout="inline">
          <Switch
            checked={place.replies}
            onCheckedChange={(replies) =>
              void attempt(() =>
                askHost("place.set", { account: place.account, place: place.place, replies }),
              )
            }
          />
        </Field>
      ) : null}
      <div className="flex justify-end gap-2">
        <Button variant="secondary" icon={Trash2} disabled={busy} onClick={() => void drop()}>
          Discard
        </Button>
        <Button variant="primary" disabled={busy || !text.trim()} onClick={() => void send()}>
          Send
        </Button>
      </div>
    </Surface>
  );
}

/** Everything the workflows need the person for. It isn't there when nothing waits. */
export function WaitingForYou() {
  const questions = useList("questions").items ?? [];
  const drafts = useList("drafts").items ?? [];
  return (
    <>
      {questions.length ? (
        <section aria-label="Questions" className="flex flex-col gap-2">
          {questions.map(({ run, workflowName, question }) => (
            <div key={`${run}:${question.key}`} className="flex flex-col gap-1.5">
              <Text size="meta" tone="muted">
                {workflowName}
              </Text>
              <ApprovalCard run={run} question={question} />
            </div>
          ))}
        </section>
      ) : null}
      {drafts.length ? (
        <section aria-label="Answers to send" className="flex flex-col gap-2">
          <Text size="meta" tone="muted">
            Answers to send
          </Text>
          {drafts.map((draft) => (
            <DraftCard key={draft.id} draft={draft} />
          ))}
        </section>
      ) : null}
      <Missed />
    </>
  );
}
