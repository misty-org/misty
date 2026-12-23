import { getCurrentWindow, UserAttentionType } from "@tauri-apps/api/window";
import { create } from "zustand";
import { refreshWatchedCachedResources } from "@/api/cache/cached_resource";
import { useUserStore } from "@/features/account/core";
import {
  agentAccountId,
  startTellingNativeTheAccount,
} from "@/features/agents/personal/agent_account";
import { disk, type FolderAnswer, type FolderQuestion } from "@/features/files";
import { hasTauriInternals } from "@/shared/platform/tauri";

/** The one question about a folder that shows now. Misty sends the next one when it closes. */
export const useFolderQuestion = create<{ question: FolderQuestion | null }>(() => ({
  question: null,
}));

const show = (question: FolderQuestion | null) => useFolderQuestion.setState({ question });

const close = (id: string) =>
  useFolderQuestion.setState((state) => (state.question?.id === id ? { question: null } : state));

let listening = false;
export function listenForFolderQuestions() {
  if (listening || !hasTauriInternals()) return;
  listening = true;
  const window = getCurrentWindow();
  const heard = Promise.all([
    window.listen<FolderQuestion>("misty://agent-folder-question", ({ payload }) => {
      const again = useFolderQuestion.getState().question?.id === payload.id;
      show(payload);
      if (!again) void window.requestUserAttention(UserAttentionType.Critical).catch(() => {});
    }),
    window.listen<{ id: string }>("misty://agent-folder-question-closed", ({ payload }) =>
      close(payload.id),
    ),
  ]);
  // Telling Misty whose window this is makes it send a question that already waits.
  void heard.then(startTellingNativeTheAccount, () => undefined);
  let account = agentAccountId();
  useUserStore.subscribe(() => {
    const next = agentAccountId();
    if (next === account) return;
    account = next;
    show(null);
  });
}

export async function answerFolderQuestion(id: string, said: FolderAnswer) {
  try {
    await disk.answerFolderQuestion(id, said);
    close(id);
  } catch (cause) {
    const open = await disk.folderQuestion().catch(() => null);
    if (open) show(open);
    else close(id);
    throw cause;
  } finally {
    void refreshWatchedCachedResources("agents/folder-grants:");
  }
}

export function folderQuestionText(question: FolderQuestion, agentName: string) {
  const doing = question.change ? "change files in" : "read files in";
  const where = question.computer ? ` on ${question.computer}` : "";
  return `${agentName} wants to ${doing} ${question.place}${where}.`;
}
