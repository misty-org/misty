const part = encodeURIComponent;
const inSpace = (spaceId: string, page: string) => `misty://open/spaces/${part(spaceId)}/${page}`;

/** A link to a chat, a thread or a message, which opens it in Misty on a computer. */
export function chatLink(
  spaceId: string,
  at: { conversationId?: string; threadId?: string; messageId?: string },
) {
  const query = [
    at.conversationId && `conversation=${part(at.conversationId)}`,
    at.threadId && `thread=${part(at.threadId)}`,
    at.messageId && `message=${part(at.messageId)}`,
  ].filter(Boolean);
  return inSpace(spaceId, `social/misty${query.length ? `?${query.join("&")}` : ""}`);
}

/** A link to a file in a Space's Library. */
export const libraryLink = (spaceId: string, fileId: string) =>
  inSpace(spaceId, `artifacts?artifact=${part(fileId)}`);
