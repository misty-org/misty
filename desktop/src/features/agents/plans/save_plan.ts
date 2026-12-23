import { filesAPI } from "@/features/agents/context-panel/files/files_api";
import { agentAccountId } from "@/features/agents/personal/agent_account";
import { currentSpaceKey } from "@/features/agents/engines/engines_api";
import { useChatFolders } from "@/features/agents/shared-folders/chat_folder";
import { normalizePlanMarkdownForExport } from "@misty/work/plans/proposed_plan";

// Save only new Markdown files inside the thread's existing grant. Never interpret
// a generated title or user-entered name as a subpath or an absolute path.
export async function savePlanToWorkspace(
  conversationId: string,
  filename: string,
  markdown: string,
) {
  const account = agentAccountId();
  const space = currentSpaceKey();
  const check = () => {
    if (!account || account !== agentAccountId() || space !== currentSpaceKey())
      throw new Error("Reopen the plan in its original Space.");
  };
  check();
  const name = filename.trim();
  if (
    !conversationId ||
    !/^[\p{L}\p{M}\p{N}_][\p{L}\p{M}\p{N}_. -]*\.md$/iu.test(name) ||
    /^(con|prn|aux|nul|com[1-9]|lpt[1-9])\./i.test(name) ||
    new TextEncoder().encode(name).length > 255
  )
    throw new Error("Enter a Markdown filename ending in .md, without a folder.");
  const folder = await useChatFolders.getState().load(conversationId);
  check();
  if (!folder.path || folder.kind !== "chat")
    throw new Error("Link a workspace to this thread first.");
  const separator = folder.path.includes("\\") ? "\\" : "/";
  const path = folder.path.replace(/[\\/]+$/, "") + separator + name;
  // project_create_file reserves a name using create_new. Existing files are never overwritten.
  await filesAPI.createFile(path);
  check();
  await filesAPI.writeFile(path, normalizePlanMarkdownForExport(markdown));
}
