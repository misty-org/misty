import { expect, it, vi } from "vitest";
import { ensureTerminalOutputListener } from "./sessions";

const listen = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/api/webview", () => ({ getCurrentWebview: () => ({ listen }) }));

it("gates concurrent PTY replay on every subscription and cleans up before retry", async () => {
  const release = vi.fn();
  let resolve!: (value: () => void) => void;
  const last = new Promise<() => void>((done) => {
    resolve = done;
  });
  listen
    .mockResolvedValueOnce(release)
    .mockRejectedValueOnce(new Error("webview disconnected"))
    .mockReturnValueOnce(last);
  const first = ensureTerminalOutputListener();
  const second = ensureTerminalOutputListener();
  expect(second).toBe(first);
  expect(listen).toHaveBeenCalledTimes(3);
  await Promise.resolve();
  expect(release).not.toHaveBeenCalled();
  resolve(release);
  await expect(first).rejects.toThrow("webview disconnected");
  expect(release).toHaveBeenCalledTimes(2);
  listen.mockResolvedValue(release);
  await ensureTerminalOutputListener();
  await ensureTerminalOutputListener();
  expect(listen).toHaveBeenCalledTimes(6);
});
