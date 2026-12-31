import type { SpaceMessage, SpacePoll } from "./messageTypes";
import type { SpaceRequest } from "./spaceRequest";

export interface CreatePollInput {
  conversation_id?: string;
  thread_root_id?: string;
  question: string;
  options: string[];
  allow_multiple?: boolean;
  ends_at?: string;
}

export function createSpacePollsAPI(request: SpaceRequest) {
  return {
    createPoll: (spaceId: string, input: CreatePollInput) =>
      request<{ message: SpaceMessage }>(`/spaces/${encodeURIComponent(spaceId)}/polls`, {
        method: "POST",
        body: JSON.stringify(input),
      }).then((res) => res.message),
    votePoll: (spaceId: string, pollId: string, optionIds: string[]) =>
      request<{ poll: SpacePoll }>(
        `/spaces/${encodeURIComponent(spaceId)}/polls/${encodeURIComponent(pollId)}/vote`,
        { method: "PUT", body: JSON.stringify({ option_ids: optionIds }) },
      ).then((res) => res.poll),
    closePoll: (spaceId: string, pollId: string) =>
      request<{ poll: SpacePoll }>(
        `/spaces/${encodeURIComponent(spaceId)}/polls/${encodeURIComponent(pollId)}/close`,
        { method: "POST" },
      ).then((res) => res.poll),
    deletePoll: (spaceId: string, pollId: string) =>
      request<void>(`/spaces/${encodeURIComponent(spaceId)}/polls/${encodeURIComponent(pollId)}`, {
        method: "DELETE",
      }),
  };
}
