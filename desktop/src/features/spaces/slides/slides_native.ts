import { invoke } from "@tauri-apps/api/core";

/** A new PowerPoint deck, as a file. */
export async function createBlankPptxBytes(): Promise<Uint8Array> {
  const { sessionId } = await invoke<{ sessionId: string }>("slides_open", {
    bytes: null,
    author: null,
    theme: null,
  });
  try {
    return new Uint8Array(
      await invoke<number[]>("slides_export", {
        sessionId,
        format: "pptx",
        slide: null,
        width: null,
      }),
    );
  } finally {
    void invoke("slides_close", { sessionId });
  }
}
