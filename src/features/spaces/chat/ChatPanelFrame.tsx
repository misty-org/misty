import type { ComponentProps, ReactNode } from "react";
import { ArrowUpRight, X } from "lucide-react";
import { FramedBar, IconButton, Surface } from "@misty/ui";
import { ChatPanelPicker } from "./ChatPanelPicker";

export function ChatPanelBar({
  onOpen,
  onClose,
  ...picker
}: ComponentProps<typeof ChatPanelPicker> & { onOpen?(): void; onClose(): void }) {
  return (
    <FramedBar start={onOpen ? <ChatPanelPicker {...picker} /> : "Chat"}>
      {onOpen && (
        <IconButton label="Open full chat" onClick={onOpen}>
          <ArrowUpRight />
        </IconButton>
      )}
      <IconButton label="Close chat" onClick={onClose}>
        <X />
      </IconButton>
    </FramedBar>
  );
}

// The shared pane owns both the outside corner and the resize seam. This
// surface can use less than its saved width while a neighboring column opens.
export function ChatPanelFrame({ onClose, children }: { onClose(): void; children: ReactNode }) {
  return (
    <Surface
      as="aside"
      tone="page"
      className="flex h-full min-w-0 max-w-full shrink-0 flex-col overflow-hidden"
      style={{ width: "var(--misty-panel-width, calc(var(--spacing) * 100))" }}
      aria-label="Chat"
      data-misty-panel="right"
      onKeyDown={(event) => {
        if (event.key !== "Escape" || event.defaultPrevented) return;
        event.preventDefault();
        onClose();
      }}
    >
      {children}
    </Surface>
  );
}
