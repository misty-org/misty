import { useState } from "react";
import { Button, useNotice } from "@misty-ui/desktop";
import { refreshWatchedCachedResources, useCachedResource } from "@/api/cache/cachedResource";
import { folderName, messageOf } from "@/features/agents/grants/folderWords";
import { useAgentAccountId } from "@/features/agents/personal/agentAccount";
import { DesktopSettingsRow as Row } from "@/features/settings";
import { invoke } from "@/native/invoke";

/** The folders the person linked for work. An agent changes one only when it is started there. */
export function LinkedFolders() {
  const account = useAgentAccountId();
  const linked = useCachedResource(account ? `agents/linked-folders:${account}` : null, () =>
    invoke<string[]>("space_folders_linked", { account }),
  );
  const [working, setWorking] = useState("");
  const [error, setError] = useState("");
  useNotice(Boolean(error), { message: error, tone: "error", onDismiss: () => setError("") });
  if (!linked.data?.length) return null;
  const forget = async (path: string) => {
    setWorking(path);
    setError("");
    try {
      await invoke("space_folder_forget", { account, path });
    } catch (cause) {
      setError(messageOf(cause, "The folder couldn't be removed. Try again."));
    }
    await refreshWatchedCachedResources("agents/linked-folders:");
    setWorking("");
  };
  return (
    <>
      <Row
        label="Folders you work in"
        description="Any agent you start in one of these can read and change it. Removing one stops the agents working there and keeps its files."
      >
        {null}
      </Row>
      {linked.data.map((path) => (
        <Row key={path} indent label={folderName(path)} description={path}>
          <Button
            aria-label={`Remove ${folderName(path)} from the folders you work in`}
            disabled={Boolean(working)}
            onClick={() => void forget(path)}
          >
            Remove
          </Button>
        </Row>
      ))}
    </>
  );
}
