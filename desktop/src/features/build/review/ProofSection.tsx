import { useEffect, useState } from "react";
import { FileVideo, Image, RotateCw, Square, Trash2 } from "lucide-react";
import {
  Badge,
  Checkbox,
  CodeBlock,
  Dialog,
  DialogBody,
  DialogContent,
  DialogHeader,
  DialogTitle,
  ListRow,
  MenuItem,
  PaneLoading,
  RowGroupSection,
  RowGroupStack,
  Text,
  type RowState,
} from "@misty-ui/desktop";
import {
  chatProof,
  proofOutput,
  removeProof,
  reviewProofItem,
  runProofAgain,
  stopProof,
  wholeProofPicture,
  type ChatProof,
  type ProofCheck,
  type ProofItem,
  type ProofPicture,
} from "@misty/agent-kit/build/proof";
import { errorText } from "@shared/lib/format";
import { useReviewAction, useReviewChat, useReviewRead, type ReviewChat } from "./useReview";

const CHANGED = "The code changed since";

export function useChatProof(chat: ReviewChat | undefined) {
  return useReviewRead<ChatProof>(
    "proof",
    chat && !chat.refused ? `proof ${chat.host} ${chat.target.conversation}` : null,
    async () => {
      if (!chat) throw new Error("This chat is gone.");
      return chatProof({ conversation: chat.target.conversation }, chat.host);
    },
    { host: chat?.host ?? null, conversation: chat?.target.conversation },
  );
}

/** Whether anything was proven yet. A chat without proof shows no section. */
export const hasProof = (proof: ChatProof | undefined) =>
  Boolean(proof && proof.checks.length + proof.pictures.length + proof.items.length);

const duration = (seconds: number) =>
  seconds < 60 ? `${seconds}s` : `${Math.floor(seconds / 60)}m ${seconds % 60}s`;

function checkState(check: ProofCheck): RowState {
  if (check.state === "running") return { kind: "working", label: "Running" };
  if (check.state !== "passed") return { kind: "failed", label: resultWords(check) };
  // An old pass isn't a pass of the code as it is now.
  return check.stale ? { kind: "waiting", label: CHANGED } : { kind: "done", label: "Passed" };
}

function resultWords(check: ProofCheck): string {
  switch (check.state) {
    case "running":
      return "Running";
    case "passed":
      return "Passed";
    case "timed_out":
      return "Took too long";
    case "stopped":
      return "Stopped";
    case "failed":
      return check.exit_code === null ? "Failed" : `Failed with code ${check.exit_code}`;
  }
}

function checkLine(check: ProofCheck): string {
  const parts = [resultWords(check)];
  if (check.state !== "running" && check.state !== "stopped") parts.push(duration(check.seconds));
  if (check.commit)
    parts.push(
      check.changed_files ? `${check.commit.slice(0, 7)} with changes` : check.commit.slice(0, 7),
    );
  if (check.on_machine) parts.push("on its own computer");
  if (check.stale) parts.push(CHANGED.toLowerCase());
  return parts.join(", ");
}

/** The checks that really ran, the pictures and the checklist of a chat, beside its change. */
export function ProofSection({ threadId }: { threadId: string }) {
  const chat = useReviewChat(threadId);
  const { data, put } = useChatProof(chat);
  const { busy, run } = useReviewAction();
  const [output, setOutput] = useState<ProofCheck>();
  const [picture, setPicture] = useState<ProofPicture>();
  if (!chat || !data || !hasProof(data)) return null;
  const { host } = chat;
  const { conversation } = chat.target;
  const change = (work: () => Promise<ChatProof>) =>
    void run(work).then((next) => next && put(next));
  const remove = (id: string) => (
    <MenuItem
      icon={Trash2}
      label="Remove"
      danger
      disabled={busy}
      onSelect={() => change(() => removeProof({ conversation, id }, host))}
    />
  );

  return (
    <RowGroupStack>
      {data.items.length ? (
        <RowGroupSection
          title="Checklist"
          count={data.items.length}
          description="Tick what you have looked at yourself. An agent can’t."
        >
          {data.items.map((item) => (
            <ListRow
              key={item.id}
              label={item.label}
              description={itemLine(item)}
              state={itemState(item)}
              trailing={
                <Checkbox
                  aria-label={`I looked at ${item.label}`}
                  checked={item.reviewed}
                  disabled={busy}
                  onCheckedChange={(next) =>
                    change(() =>
                      reviewProofItem(
                        { conversation, item_id: item.id, reviewed: next === true },
                        host,
                      ),
                    )
                  }
                />
              }
              menu={remove(item.id)}
            />
          ))}
        </RowGroupSection>
      ) : null}
      {data.checks.length ? (
        <RowGroupSection title="Checks" count={data.checks.length}>
          {data.checks.map((check) => (
            <ListRow
              key={check.id}
              label={check.label}
              description={checkLine(check)}
              state={checkState(check)}
              onOpen={() => setOutput(check)}
              menu={
                <>
                  {check.state === "running" ? (
                    <MenuItem
                      icon={Square}
                      label="Stop"
                      onSelect={() =>
                        change(() => stopProof({ conversation, check_id: check.id }, host))
                      }
                    />
                  ) : (
                    <MenuItem
                      icon={RotateCw}
                      label="Run again"
                      disabled={busy}
                      onSelect={() =>
                        change(() => runProofAgain({ conversation, check_id: check.id }, host))
                      }
                    />
                  )}
                  {remove(check.id)}
                </>
              }
            />
          ))}
        </RowGroupSection>
      ) : null}
      {data.pictures.length ? (
        <RowGroupSection title="Pictures and recordings" count={data.pictures.length}>
          {data.pictures.map((shot) => (
            <ListRow
              key={shot.id}
              leading={shot.kind === "video" ? FileVideo : Image}
              label={shot.label}
              badge={shot.stale ? <Badge variant="outline">{CHANGED}</Badge> : undefined}
              onOpen={() => setPicture(shot)}
              menu={remove(shot.id)}
            />
          ))}
        </RowGroupSection>
      ) : null}
      {output ? (
        <Output
          check={data.checks.find((check) => check.id === output.id) ?? output}
          chat={chat}
          onClose={() => setOutput(undefined)}
        />
      ) : null}
      {picture ? (
        <Picture picture={picture} chat={chat} onClose={() => setPicture(undefined)} />
      ) : null}
    </RowGroupStack>
  );
}

function itemLine(item: ProofItem): string | undefined {
  if (item.skipped) return `Not done: ${item.skipped}`;
  if (item.done && item.stale) return "Not proven on the code as it is now";
  return undefined;
}

function itemState(item: ProofItem): RowState {
  if (!item.done) return { kind: "none" };
  return item.stale
    ? { kind: "waiting", label: "Not proven on the code as it is now" }
    : { kind: "done", label: "Proven by a check" };
}

function Output({
  check,
  chat,
  onClose,
}: {
  check: ProofCheck;
  chat: ReviewChat;
  onClose(): void;
}) {
  const [read, setRead] = useState<{ text: string; cut: boolean; failed?: boolean }>();
  const { host } = chat;
  const { conversation } = chat.target;
  useEffect(() => {
    let alive = true;
    void proofOutput({ conversation, check_id: check.id }, host)
      .then((found) => alive && setRead(found))
      .catch((error: unknown) => {
        if (alive) setRead({ text: errorText(error), cut: false, failed: true });
      });
    return () => {
      alive = false;
    };
  }, [check.id, check.state, conversation, host]);
  return (
    <Dialog open onOpenChange={(open) => !open && onClose()}>
      <DialogContent size="lg" layout="scroll">
        <DialogHeader>
          <DialogTitle>{check.label}</DialogTitle>
        </DialogHeader>
        <DialogBody className="grid min-w-0 content-start gap-3">
          <CodeBlock code={check.command} wrap />
          <Text size="meta" tone="muted" wrap>
            {checkLine(check)}
          </Text>
          {!read ? (
            <PaneLoading inline label="Loading the output" />
          ) : read.failed ? (
            <Text size="meta" tone="danger" wrap>
              {read.text}
            </Text>
          ) : read.text ? (
            <>
              {read.cut ? (
                <Text size="caption" tone="muted" wrap>
                  Only the end of the output was kept.
                </Text>
              ) : null}
              <CodeBlock code={read.text} wrap />
            </>
          ) : (
            <Text size="meta" tone="muted">
              {check.state === "running" ? "The output shows when it ends" : "It printed nothing"}
            </Text>
          )}
        </DialogBody>
      </DialogContent>
    </Dialog>
  );
}

function Picture({
  picture,
  chat,
  onClose,
}: {
  picture: ProofPicture;
  chat: ReviewChat;
  onClose(): void;
}) {
  const [shown, setShown] = useState<{ url?: string; problem?: string }>({});
  const { host } = chat;
  const { conversation } = chat.target;
  useEffect(() => {
    let alive = true;
    let url: string | undefined;
    void wholeProofPicture({ conversation, picture_id: picture.id }, host)
      .then(({ parts, type }) => {
        if (!alive) return;
        url = URL.createObjectURL(new Blob(parts, { type }));
        setShown({ url });
      })
      .catch((error: unknown) => alive && setShown({ problem: errorText(error) }));
    return () => {
      alive = false;
      if (url) URL.revokeObjectURL(url);
    };
  }, [conversation, host, picture.id]);
  return (
    <Dialog open onOpenChange={(open) => !open && onClose()}>
      <DialogContent size="media">
        <DialogHeader>
          <DialogTitle>{picture.label}</DialogTitle>
        </DialogHeader>
        <DialogBody className="grid min-h-0 place-items-center">
          {shown.problem ? (
            <Text size="meta" tone="danger" wrap>
              {shown.problem}
            </Text>
          ) : !shown.url ? (
            <PaneLoading inline label="Loading" />
          ) : picture.kind === "video" ? (
            <video src={shown.url} controls className="max-h-full max-w-full" />
          ) : (
            <img
              src={shown.url}
              alt={picture.label}
              className="max-h-full max-w-full object-contain"
            />
          )}
        </DialogBody>
      </DialogContent>
    </Dialog>
  );
}
