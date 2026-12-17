import type { RefObject } from "react";
import { notify } from "@misty/ui";
import { useMistyDraftAttachments } from "@/features/agents/conversations/composer/draft_attachments";
import type { PromptStashEntry } from "@/features/agents/conversations/composer/prompt_stash";
import { AgentReplyTarget } from "@/features/agents/conversations/view/AgentComposeNotices";
import { revealCitation, type CitationSource, type DraftQuote } from "./assistant_selection";
import { CitationComment } from "./CitationComment";

type Reply = NonNullable<PromptStashEntry["reply"]>;
// Keep source offsets and surrounding context local. Only selected excerpts
// enter the existing reply payload, including on edit, stash and retry.
function combine(quotes: readonly DraftQuote[]): Reply | undefined {
  if (!quotes.length) return;
  if (quotes.length === 1 && !quotes[0].source)
    return { text: quotes[0].text, mine: quotes[0].mine };
  return { text: quotes.map((quote) => quote.text).join("\n\n"), mine: false, quotes };
}

export function addCitation(reply: Reply | undefined, source: CitationSource): Reply {
  const quotes = reply?.quotes ?? (reply ? [{ mine: reply.mine, text: reply.text }] : []);
  if (
    reply &&
    reply.quotes?.some(
      (quote) =>
        quote.source?.messageId === source.messageId &&
        quote.source.segment === source.segment &&
        quote.source.selector.start === source.selector.start &&
        quote.text === source.selector.text,
    )
  )
    return reply;
  return combine([...quotes, { text: source.selector.text, mine: false, source }])!;
}

export function useThreadCitations(scope: string) {
  const generation = useMistyDraftAttachments((state) => state.generation);
  const target = useMistyDraftAttachments((state) => state.replies[scope]);
  const update = (change: (current: Reply | undefined) => Reply | undefined) => {
    useMistyDraftAttachments.setState((state) => {
      if (state.generation !== generation) return state;
      const previous = state.replies[scope];
      const next = change(previous);
      if (next === previous) return state;
      const replies = { ...state.replies };
      if (next) replies[scope] = next;
      else delete replies[scope];
      return { replies };
    });
  };
  const setReply = (text: string, mine = false, quotes?: readonly DraftQuote[]) => {
    update(() => (text ? { text, mine, ...(quotes ? { quotes } : {}) } : undefined));
  };
  const cite = (source: CitationSource) => {
    update((current) => addCitation(current, source));
  };
  const remove = (index: number) => {
    update((current) => {
      if (current !== target) return current;
      return combine(current?.quotes?.filter((_, i) => i !== index) ?? []);
    });
  };
  const annotate = (quote: DraftQuote, comment: string) => {
    update((current) => {
      if (!quote.source || !current?.quotes?.includes(quote)) return current;
      return combine(
        current.quotes.map((item) =>
          item === quote ? { ...item, comment: comment.trim() || undefined } : item,
        ),
      );
    });
  };
  return { target, setReply, cite, remove, annotate };
}

export function ThreadCitations({
  agentName,
  target,
  remove,
  annotate,
  root,
}: {
  agentName: string;
  target: Reply | undefined;
  remove: (index: number) => void;
  annotate?: (quote: DraftQuote, comment: string) => void;
  root: RefObject<HTMLElement | null>;
}) {
  if (!target) return null;
  const quotes: readonly DraftQuote[] = target.quotes ?? [target];
  const showSource = (source: CitationSource) => {
    const viewport = root.current?.querySelector<HTMLElement>(".agent-conversation-scroll");
    if (!viewport || !revealCitation(viewport, source))
      notify({ message: "The original reply is no longer visible in this thread.", tone: "error" });
  };
  return (
    <div className="max-h-32 min-w-0 overflow-y-auto overscroll-contain">
      {quotes.map((quote, index) => {
        const source = quote.source;
        return (
          <AgentReplyTarget
            key={
              source
                ? JSON.stringify([
                    source.messageId,
                    source.segment,
                    source.selector.start,
                    source.selector.end,
                  ])
                : "reply"
            }
            agentName={agentName}
            mine={quote.mine}
            reply={quote.text}
            comment={quote.comment}
            commentEditor={
              source && annotate && <CitationComment quote={quote} annotate={annotate} />
            }
            cancel={() => remove(index)}
            onSource={source ? () => showSource(source) : undefined}
          />
        );
      })}
    </div>
  );
}
