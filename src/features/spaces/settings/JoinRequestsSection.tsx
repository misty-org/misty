import { useCallback, useEffect, useState } from "react";
import { Button, PersonRow, RowGroupSection, notify } from "@misty/ui";
import type { Space, SpaceEvent } from "@/features/spaces/api/dto/entities";
import { useSpacesStore } from "@/features/spaces/list/use_spaces_store";
import { spaceCan } from "@/features/spaces/roles/use_space_roles";
import { onWindowFocus } from "@/shared/platform/window_focus";
import { PersonFace } from "./PersonFace";
import { spaceJoinRequestsAPI, type SpaceJoinRequest } from "./space_security";

export function canAnswerJoinRequests(space: Space) {
  return spaceCan(space, "members.remove");
}

export function joinRequestsAfter(
  requests: SpaceJoinRequest[],
  event: Pick<SpaceEvent, "type" | "payload">,
): SpaceJoinRequest[] {
  const userId = typeof event.payload.user_id === "string" ? event.payload.user_id : "";
  if (!userId) return requests;
  const rest = requests.filter((item) => item.user_id !== userId);
  if (event.type !== "member.requested") return rest;
  const payload = event.payload as Partial<SpaceJoinRequest>;
  return [
    ...rest,
    {
      user_id: userId,
      name: payload.name ?? "",
      avatar_version: payload.avatar_version ?? 0,
      invited_by_user_id: payload.invited_by_user_id ?? "",
      invited_by_name: payload.invited_by_name ?? "",
      created_at: payload.created_at ?? "",
    },
  ];
}

export function useJoinRequests(space: Space) {
  const allowed = canAnswerJoinRequests(space);
  const spaceId = space.id;
  const [loaded, setLoaded] = useState<{ spaceId: string; requests: SpaceJoinRequest[] }>({
    spaceId: "",
    requests: [],
  });
  const load = useCallback(() => {
    if (!allowed) return;
    void spaceJoinRequestsAPI
      .list(spaceId)
      .then((requests) => setLoaded({ spaceId, requests }))
      .catch(() => undefined);
  }, [allowed, spaceId]);
  useEffect(() => {
    load();
    return onWindowFocus(load);
  }, [load]);
  useEffect(() => {
    if (!allowed) return;
    const onEvent = (event: Event) => {
      const detail = (event as CustomEvent<SpaceEvent>).detail;
      if (detail?.space_id !== spaceId) return;
      setLoaded((current) => ({
        spaceId,
        requests: joinRequestsAfter(current.spaceId === spaceId ? current.requests : [], detail),
      }));
    };
    window.addEventListener("misty:space-join-request-event", onEvent);
    return () => window.removeEventListener("misty:space-join-request-event", onEvent);
  }, [allowed, spaceId]);
  const settle = useCallback(
    (userId: string) =>
      setLoaded((current) => ({
        ...current,
        requests: current.requests.filter((item) => item.user_id !== userId),
      })),
    [],
  );
  return { requests: allowed && loaded.spaceId === spaceId ? loaded.requests : [], settle };
}

function requestLine(request: SpaceJoinRequest) {
  return request.invited_by_name ? `Invited by ${request.invited_by_name}` : "Waiting to join";
}

export function JoinRequestsSection(props: {
  space: Space;
  requests: SpaceJoinRequest[];
  onSettled: (userId: string) => void;
}) {
  const { space, onSettled } = props;
  const [answering, setAnswering] = useState<string | null>(null);

  const answer = async (request: SpaceJoinRequest, approve: boolean) => {
    setAnswering(request.user_id);
    try {
      await spaceJoinRequestsAPI.decide(space.id, request.user_id, approve);
      onSettled(request.user_id);
      if (approve)
        await useSpacesStore
          .getState()
          .loadMembers(space.id)
          .catch(() => undefined);
    } catch {
      notify({
        message: approve
          ? `${request.name} couldn't be let in. Try again.`
          : `${request.name}'s request couldn't be refused. Try again.`,
        tone: "error",
      });
    } finally {
      setAnswering(null);
    }
  };

  if (!props.requests.length) return null;
  return (
    <RowGroupSection title="Requests" count={props.requests.length}>
      {props.requests.map((request) => (
        <PersonRow
          key={request.user_id}
          face={
            <PersonFace
              id={request.user_id}
              name={request.name}
              pictureVersion={request.avatar_version}
              noPresence
            />
          }
          name={request.name}
          line={requestLine(request)}
          actions={
            <>
              <Button
                variant="quiet"
                size="sm"
                disabled={answering === request.user_id}
                onClick={() => void answer(request, false)}
              >
                Refuse
              </Button>
              <Button
                variant="secondary"
                size="sm"
                disabled={answering === request.user_id}
                onClick={() => void answer(request, true)}
              >
                Approve
              </Button>
            </>
          }
        />
      ))}
    </RowGroupSection>
  );
}
