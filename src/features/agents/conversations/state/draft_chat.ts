export const DRAFT_CHAT = "draft";

export const chatKey = (conversationId: string | null | undefined) => conversationId || DRAFT_CHAT;
