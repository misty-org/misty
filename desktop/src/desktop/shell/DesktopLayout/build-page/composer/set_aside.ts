import { useEffect } from "react";
import { create } from "zustand";
import {
  changeDocument,
  localDocuments,
  readDocument,
  useAgentAccountId,
} from "@/features/agents/composer_controls";
import {
  chatFileToBlob,
  type ChatFile,
} from "@/desktop/shell/DesktopLayout/build-page/workspaces/chat_files";

interface AsideFile extends Pick<ChatFile, "name" | "mimeType" | "byteSize" | "savedPath"> {
  /** The document that holds what is in it. A large file is in the chat's media folder instead. */
  document?: string;
}

/** A message put away before it was sent, with its files. */
export interface AsidePrompt {
  id: string;
  text: string;
  files: AsideFile[];
}

/** One chat's messages that were set aside, on this computer. */
export interface AsideChat {
  account: string;
  conversationId: string;
}

const most = 20;
const listOf = ({ conversationId }: AsideChat) => `${conversationId}:aside`;

// Loaded once for each chat. What is saved is in the same database as the chats, so it survives a restart.
const useAsides = create<Record<string, AsidePrompt[]>>(() => ({}));
const keyOf = ({ account, conversationId }: AsideChat) => JSON.stringify([account, conversationId]);
const none: AsidePrompt[] = [];

export function useSetAside(conversationId: string | undefined) {
  const account = useAgentAccountId();
  const chat =
    account && conversationId && localDocuments.available() ? { account, conversationId } : null;
  const key = chat ? keyOf(chat) : "";
  const prompts = useAsides((all) => all[key]) ?? none;
  useEffect(() => {
    if (!key || !account || !conversationId) return;
    let gone = false;
    void readDocument(account, "composer", listOf({ account, conversationId }), () => none)
      .then((saved) => {
        if (!gone && Array.isArray(saved)) useAsides.setState({ [key]: saved });
      })
      .catch(() => undefined);
    return () => {
      gone = true;
    };
  }, [account, conversationId, key]);
  return { chat, prompts };
}

async function changeList(chat: AsideChat, change: (prompts: AsidePrompt[]) => AsidePrompt[]) {
  const prompts = await changeDocument<AsidePrompt[], AsidePrompt[]>(
    chat.account,
    "composer",
    listOf(chat),
    () => [],
    (saved) => {
      const next = change(Array.isArray(saved) ? saved : []);
      return { next, result: next };
    },
  );
  useAsides.setState({ [keyOf(chat)]: prompts });
}

const writeFile = ({ account }: AsideChat, document: string, dataUrl: string) =>
  changeDocument<{ dataUrl: string }, void>(
    account,
    "composer",
    document,
    () => ({ dataUrl }),
    () => ({ next: { dataUrl }, result: undefined }),
  );

const readFile = async ({ account }: AsideChat, document: string) =>
  (await readDocument(account, "composer", document, () => ({ dataUrl: "" }))).dataUrl;

const dropFiles = ({ account }: AsideChat, { files }: AsidePrompt) =>
  Promise.all(
    files.map(({ document }) =>
      document ? localDocuments.remove(account, "composer", document) : undefined,
    ),
  );

/** Puts a message away. It is safe on this computer once this returns. */
export async function setAside(chat: AsideChat, text: string, files: readonly ChatFile[]) {
  const id = crypto.randomUUID();
  const prompt: AsidePrompt = { id, text, files: [] };
  try {
    for (const [index, file] of files.entries()) {
      const { name, mimeType, byteSize, savedPath, previewUrl } = file;
      if (savedPath) {
        prompt.files.push({ name, mimeType, byteSize, savedPath });
        continue;
      }
      if (!previewUrl.startsWith("data:")) throw new Error(`${name} can’t be set aside.`);
      const document = `${listOf(chat)}:${id}:${index}`;
      prompt.files.push({ name, mimeType, byteSize, document });
      await writeFile(chat, document, previewUrl);
    }
    await changeList(chat, (prompts) => {
      if (prompts.length >= most)
        throw new Error(`A chat can keep ${most} messages aside. Bring one back or delete one.`);
      return [...prompts, prompt];
    });
  } catch (error) {
    await dropFiles(chat, prompt).catch(() => undefined);
    throw error;
  }
}

/** The files of a message that was set aside, ready for the message box. */
export function asideFiles(chat: AsideChat, prompt: AsidePrompt): Promise<File[]> {
  return Promise.all(
    prompt.files.map(async ({ document, ...file }, index) => {
      const previewUrl = document ? await readFile(chat, document) : "";
      const blob = await chatFileToBlob({
        ...file,
        id: `${prompt.id}:${index}`,
        previewUrl,
        width: 0,
        height: 0,
        state: "ready",
      });
      return new File([blob], file.name, { type: file.mimeType });
    }),
  );
}

/** Takes a message off the list. What it returns puts it back. */
export async function removeAside(chat: AsideChat, prompt: AsidePrompt) {
  const contents = await Promise.all(
    prompt.files.map(({ document }) => (document ? readFile(chat, document) : "")),
  );
  await changeList(chat, (prompts) => prompts.filter(({ id }) => id !== prompt.id));
  await dropFiles(chat, prompt);
  return async () => {
    for (const [index, { document }] of prompt.files.entries())
      if (document) await writeFile(chat, document, contents[index]!);
    await changeList(chat, (prompts) => [...prompts, prompt]);
  };
}

/** Drops everything a deleted chat had set aside. */
export async function forgetAside(account: string, conversationId: string) {
  if (!account || !localDocuments.available()) return;
  const list = listOf({ account, conversationId });
  const saved = await localDocuments.list(account, "composer");
  await Promise.all(
    saved
      .filter((id) => id === list || id.startsWith(`${list}:`))
      .map((id) => localDocuments.remove(account, "composer", id)),
  );
  useAsides.setState({ [keyOf({ account, conversationId })]: [] });
}
