import type { PromptStashEntry } from "@/features/agents/conversations/composer/prompt_stash";

// Store selectors only in the local draft. Send the user's note outside each
// quoted block, keeping the existing Markdown payload for unannotated replies.
export function composeReply(reply: PromptStashEntry["reply"], prompt: string) {
  if (!reply?.text) return prompt;
  if (!reply.quotes?.some((quote) => quote.comment)) return replyPrompt(reply.text, prompt);
  return [
    ...reply.quotes.map((quote) => replyPrompt(quote.text, quote.comment?.trim() ?? "").trimEnd()),
    prompt,
  ].join("\n\n");
}

export function replyPrompt(quote: string, prompt: string) {
  const quoted = quote
    .trim()
    .split("\n")
    .map((line) => `> ${line}`.trimEnd())
    .join("\n");
  return `${quoted}\n\n${prompt}`;
}

export function splitReplyQuote(content: string) {
  const match = /^((?:>.*(?:\n|$))+)\n*([\s\S]*)$/.exec(content);
  if (!match || !match[2].trim()) return { body: content };
  return {
    quote: match[1].replace(/^> ?/gm, "").trim(),
    body: match[2],
  };
}
