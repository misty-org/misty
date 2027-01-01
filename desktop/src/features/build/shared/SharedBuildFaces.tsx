import { useEffect, useState } from "react";
import { FaceStack } from "@misty-ui/desktop";
import { subscribeAccountEvents } from "@api/accountEvents";
import {
  sharedBuildChatHereTopic,
  sharedHereEveryMs,
  type SharedBuildChatPerson,
} from "@misty/live/spaces/sharedBuildChats";
import { SharedFace } from "./SharedFaces";
import { sharedBuildChatsAPI } from "./sharedBuildChatStore";

/** The faces of those who look at a shared chat now. While it shows, the others see this person too. */
export function SharedBuildFaces({
  account,
  sessionId,
  spaceId,
}: {
  account: string;
  sessionId: string;
  spaceId: string;
}) {
  const [here, setHere] = useState<SharedBuildChatPerson[]>([]);

  useEffect(() => {
    let active = true;
    const look = () =>
      void sharedBuildChatsAPI.peopleHere(sessionId).then(
        (people) => active && setHere(people),
        // Without an answer the last one stays; an ended share is told by the chat itself.
        () => undefined,
      );
    look();
    // Someone who closed Misty without a word is only missed by looking again.
    const again = window.setInterval(look, 2 * sharedHereEveryMs);
    const stop = subscribeAccountEvents(account, ({ topic, id }) => {
      if (topic === "reset" || (topic === sharedBuildChatHereTopic && (!id || id === sessionId)))
        look();
    });
    return () => {
      active = false;
      window.clearInterval(again);
      stop();
    };
  }, [account, sessionId]);

  useEffect(() => {
    const say = () => {
      if (document.visibilityState !== "visible") return;
      void sharedBuildChatsAPI.here(sessionId, true).catch(() => undefined);
    };
    say();
    const again = window.setInterval(say, sharedHereEveryMs);
    document.addEventListener("visibilitychange", say);
    return () => {
      window.clearInterval(again);
      document.removeEventListener("visibilitychange", say);
      void sharedBuildChatsAPI.here(sessionId, false).catch(() => undefined);
    };
  }, [sessionId]);

  if (!here.length) return null;
  return (
    <FaceStack
      people={here.map(({ user_id, name }) => ({
        id: user_id,
        name,
        face: <SharedFace spaceId={spaceId} userId={user_id} size="sm" />,
      }))}
      label={`${here.length} here`}
    />
  );
}
