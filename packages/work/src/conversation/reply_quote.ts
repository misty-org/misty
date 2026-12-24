export function splitReplyQuote(content: string) {
  const match = /^((?:>.*(?:\n|$))+)\n*([\s\S]*)$/.exec(content);
  if (!match || !match[2]?.trim()) return { body: content };
  return {
    quote: match[1]!.replace(/^> ?/gm, "").trim(),
    body: match[2],
  };
}

/** A message about something said earlier, as `splitReplyQuote` reads it. */
export const withReplyQuote = (quote: string, body: string) =>
  `${quote.trim().replace(/^/gm, "> ")}\n\n${body}`;
