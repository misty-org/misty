import { fireEvent, screen, within } from "@testing-library/react";
import { vi } from "vitest";
import type { SpaceMessage } from "@/features/spaces/api/dto/entities";

export function message(id: string, extra: Partial<SpaceMessage> = {}): SpaceMessage {
  return {
    id,
    seq: 1,
    space_id: "sp",
    conversation_id: "c",
    sender_user_id: "ana",
    sender_name: "Ana",
    sender_kind: "person",
    content: [{ type: "text", text: `text of ${id}` }],
    artifacts: [],
    reactions: [],
    created_at: "2026-11-30T10:00:00Z",
    ...extra,
  } as SpaceMessage;
}

export function handlers() {
  return {
    onEditingText: vi.fn(),
    onCancelEditing: vi.fn(),
    onSaveEdited: vi.fn((event: Event) => event.preventDefault()),
    onReply: vi.fn(),
    onToggleReaction: vi.fn(),
    onBeginEditing: vi.fn(),
    onDelete: vi.fn(),
    onOpenNode: vi.fn(),
    onError: vi.fn(),
    onReload: vi.fn(),
    onRetry: vi.fn(),
    onJumpToMessage: vi.fn(),
    onStarter: vi.fn(),
    onScroll: vi.fn(),
  };
}

export function openMore(row: HTMLElement) {
  fireEvent.pointerDown(within(row).getByRole("button", { name: "More" }), {
    button: 0,
    ctrlKey: false,
    pointerType: "mouse",
  });
}

export function rowOf(text: string) {
  return screen.getByText(text).closest("[id^='message-']") as HTMLElement;
}
