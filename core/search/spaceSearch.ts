import { spacePath } from "@misty/live/spaces/spaceRequest";

/** Something written in a Space that the server found. */
export interface SpaceTextHit {
  kind: "message" | "task";
  id: string;
  spaceId: string;
  /** Who wrote the message, or the task's key and title. */
  title: string;
  text: string;
  /** Who wrote the message. */
  authorId?: string;
  /** Where a message was sent. Left out for the Space's own chat. */
  conversationId?: string;
  /** The message whose thread a message is in. */
  threadId?: string;
  updatedAt?: string;
}

type Request = <T>(path: string, init: { signal?: AbortSignal }) => Promise<T>;

interface SaidMessage {
  id: string;
  sender_name: string;
  sender_user_id?: string;
  content: readonly ({ type: "text"; text: string } | { type: string; label: string })[];
  conversation_id?: string;
  thread_root_id?: string;
  created_at: string;
}

interface FoundTask {
  task: { id: string; key: string; title: string };
  excerpt: string;
}

const plainText = (content: SaidMessage["content"]) =>
  content.map((span) => ("text" in span ? span.text : `@${span.label}`)).join("");

/** Finds messages and tasks in one Space. What one kind found stays when the other can't be searched. */
export const createSpaceSearch =
  (request: Request) =>
  async (
    spaceId: string,
    query: string,
    {
      signal,
      messages = true,
      tasks = true,
      limit = 20,
    }: { signal?: AbortSignal; messages?: boolean; tasks?: boolean; limit?: number } = {},
  ): Promise<SpaceTextHit[]> => {
    const q = query.trim();
    if (!spaceId || !q) return [];
    const base = spacePath(spaceId);
    const said = async () => {
      const words = new URLSearchParams({ q, limit: String(limit) });
      const answer = await request<{ messages?: SaidMessage[] }>(
        `${base}/messages/search?${words}`,
        { signal },
      );
      return (answer.messages ?? []).map((message): SpaceTextHit => ({
        kind: "message",
        id: message.id,
        spaceId,
        title: message.sender_name || "Message",
        text: plainText(message.content),
        authorId: message.sender_user_id || undefined,
        conversationId: message.conversation_id || undefined,
        threadId: message.thread_root_id || undefined,
        updatedAt: message.created_at,
      }));
    };
    const planned = async () => {
      const answer = await request<{ hits?: FoundTask[] }>(
        `${base}/tasks/search?${new URLSearchParams({ q })}`,
        { signal },
      );
      return (answer.hits ?? []).map(({ task, excerpt }): SpaceTextHit => ({
        kind: "task",
        id: task.id,
        spaceId,
        title: `${task.key} ${task.title}`,
        text: excerpt,
      }));
    };
    const answers = await Promise.allSettled([
      ...(messages ? [said()] : []),
      ...(tasks ? [planned()] : []),
    ]);
    signal?.throwIfAborted();
    const failed = answers.find((answer) => answer.status === "rejected");
    if (failed && answers.every((answer) => answer.status === "rejected")) throw failed.reason;
    return answers.flatMap((answer) => (answer.status === "fulfilled" ? answer.value : []));
  };
