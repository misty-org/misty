import { useEffect, useState } from "react";
import { nativeSessionId } from "./run_prompt";

/** What this computer's background program calls a conversation, once that is known. */
export function useHostSession(
  account: string,
  workspaceId: string,
  conversationId: string,
): string {
  const [session, setSession] = useState("");
  useEffect(() => {
    let current = true;
    void nativeSessionId({ account, workspaceId, conversationId }).then((id) => {
      if (current) setSession(id);
    });
    return () => {
      current = false;
    };
  }, [account, conversationId, workspaceId]);
  return session;
}
