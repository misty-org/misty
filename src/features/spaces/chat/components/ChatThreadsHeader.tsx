import type { ReactNode } from "react";
import { X } from "lucide-react";
import { FramedBar, IconButton, Text } from "@misty/ui";

export function ChatThreadsHeader(props: { onClose(): void; children?: ReactNode }) {
  return (
    <FramedBar
      start={
        <Text as="h2" size="control" weight="semibold" tone="bright" className="min-w-0">
          Threads
        </Text>
      }
    >
      {props.children}
      <IconButton label="Close threads" onClick={props.onClose}>
        <X />
      </IconButton>
    </FramedBar>
  );
}
