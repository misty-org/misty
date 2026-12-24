export const PROMPT_LINK_MAX_PROMPT_LENGTH = 8_000;

/** A link that opens Misty with a new conversation about this, to read over and send. */
export const buildPromptLink = (text: string) => `misty://new?prompt=${encodeURIComponent(text)}`;
