import { markdownToSpokenText } from "@/features/agents/conversations/view/read_aloud";

const MOST_SENTENCES = 3;
const MOST_CHARS = 280;
const REST_IS_THERE = "The rest is in the chat.";

export const sentencesOf = (text: string): string[] =>
  text
    .split(/(?<=[.!?…])\s+/)
    .map((sentence) => sentence.trim())
    .filter(Boolean);

function cut(sentence: string): string {
  if (sentence.length <= MOST_CHARS) return sentence;
  return `${sentence.slice(0, sentence.lastIndexOf(" ", MOST_CHARS)).replace(/[,;:]$/, "")}…`;
}

/** The first sentence of a reply that is still being written, once that sentence is whole. */
export function openingOf(reply: string, whole: boolean): string {
  const sentences = sentencesOf(markdownToSpokenText(reply));
  // The last one may still be growing.
  return cut((whole ? sentences : sentences.slice(0, -1))[0] ?? "");
}

/** A reply as someone would say it: its first few sentences, and where the rest is. */
export function briefOf(reply: string, alreadySaid = ""): string {
  const sentences = sentencesOf(markdownToSpokenText(reply));
  if (alreadySaid && sentences.length && cut(sentences[0]!) === alreadySaid) sentences.shift();
  const said: string[] = [];
  let length = 0;
  for (const sentence of sentences) {
    if (said.length && (said.length >= MOST_SENTENCES || length + sentence.length > MOST_CHARS))
      break;
    said.push(cut(sentence));
    length += sentence.length;
  }
  if (said.length < sentences.length || said.some((sentence) => sentence.endsWith("…"))) {
    said.push(REST_IS_THERE);
  }
  return said.join(" ");
}

/** What was said, without the marks a speech model writes for noise and silence. */
export function wordsHeard(transcript: string): string {
  const text = transcript
    .replace(/\[[^\]]*\]|\([^)]*\)|\*[^*]*\*|♪/g, " ")
    .replace(/\s+/g, " ")
    .trim();
  if (!/[\p{L}\p{N}]/u.test(text)) return "";
  return /^(you|thanks for watching)[.!]?$/i.test(text) ? "" : text;
}

const wordsOf = (text: string) => text.toLowerCase().match(/[\p{L}\p{N}']+/gu) ?? [];

/** Whether what the microphone heard is only the agent's own voice coming back. */
export function isEcho(heard: string, spoken: string): boolean {
  const words = wordsOf(heard);
  if (words.length < 3) return false;
  const known = new Set(wordsOf(spoken));
  return words.filter((word) => known.has(word)).length / words.length >= 0.8;
}

/** An answer to a proposal has to be all that was said, so a sentence that starts alike isn't one. */
export function answerToProposal(heard: string): "approve" | "decline" | undefined {
  const text = heard.trim();
  const only = (words: string) =>
    new RegExp(`^(?:(?:yes|yeah|ok|okay|no)[,.]? )?(?:${words})(?: (?:it|that|this))?[.!]*$`, "i");
  if (only("approve|approved|confirm|accept|go ahead").test(text) && !/^no\b/i.test(text)) {
    return "approve";
  }
  return only("decline|reject|deny|cancel|don['’]t do").test(text) ? "decline" : undefined;
}
