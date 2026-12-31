import { TypingLine } from "@misty-ui/desktop";
import { typingLabel } from "@/shared/lib/typingLabel";

export interface SharedChatTypingBarProps {
  /** Teammates currently typing in this shared chat. */
  names?: readonly string[];
  /** Optional preformatted label override. */
  label?: string;
}

/** Shows who is currently typing in a shared workspace chat, right above the composer. */
export function SharedChatTypingBar({ names, label }: SharedChatTypingBarProps) {
  const resolved = label ?? (names?.length ? typingLabel([...names]) : "");
  return <TypingLine label={resolved || undefined} />;
}
