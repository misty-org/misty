import { invoke } from "@tauri-apps/api/core";

/** A new Word document, as a file. */
export async function createBlankDocxBytes(): Promise<Uint8Array> {
  const { sessionId } = await invoke<{ sessionId: string }>("docs_open", {
    bytes: null,
    author: null,
  });
  try {
    return new Uint8Array(
      await invoke<ArrayBuffer | number[]>("docs_export", { sessionId, format: "docx" }),
    );
  } finally {
    void invoke("docs_close", { sessionId });
  }
}
