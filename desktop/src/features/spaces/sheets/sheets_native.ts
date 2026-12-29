import { invoke } from "@tauri-apps/api/core";

/** A new Excel workbook, as a file. */
export async function createBlankXlsxBytes(): Promise<Uint8Array> {
  const { sessionId } = await invoke<{ sessionId: string }>("sheets_open", {
    bytes: null,
    filename: null,
    author: null,
  });
  try {
    return new Uint8Array(
      await invoke<ArrayBuffer | number[]>("sheets_export", { sessionId, format: "xlsx" }),
    );
  } finally {
    void invoke("sheets_close", { sessionId });
  }
}
