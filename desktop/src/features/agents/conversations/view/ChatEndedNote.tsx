import { Surface, Text } from "@misty-ui/desktop";

/** Tells the owner that a conversation won't go on by itself, until their next message. */
export function ChatEndedNote({ message }: { message: string }) {
  if (!message) return null;
  return (
    <div className="px-4 py-1.5">
      <Surface tone="faint" edge="hairline" radius="lg" role="status" className="px-3 py-2">
        <Text size="meta" tone="muted" wrap>
          {message}
        </Text>
      </Surface>
    </div>
  );
}
