import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({
  spaceRequest: vi.fn(),
  generation: 0,
  transitioning: false,
  token: "token-1" as string | null,
  httpRequest: vi.fn(),
  direct: false,
}));

vi.mock("./api", async (original) => ({
  ...(await original<object>()),
  spaceRequest: mocks.spaceRequest,
}));
vi.mock("@/api/client/session", async (original) => ({
  ...(await original<object>()),
  readAPISessionGeneration: () => mocks.generation,
  isAPISessionTransitioning: () => mocks.transitioning,
  readAPIAuthToken: async () => mocks.token,
}));
vi.mock("@/api/client/http", () => ({ httpRequest: mocks.httpRequest }));
vi.mock("@/shared/platform/tauri", () => ({
  hasTauriInternals: () => true,
  safeTauriAssetUrl: (path: string) => `asset://${path}`,
}));

import { provideDirectSpaceCheck } from "./attachment_paths";
import { spaceAttachmentsAPI } from "./attachments";
import {
  discardUnsentAttachment,
  toHex,
  transferLibraryObject,
  uploadLibraryBlob,
  uploadLibraryPath,
} from "./library_upload";
import { downloadProtectedFile, fetchProtectedBlob } from "./protected_download";
import { SpaceRequestError } from "./api";

type Behavior = {
  status?: number;
  error?: boolean;
  progress?: [number, number];
  switchAccount?: boolean;
};

class FakeRequest {
  static made: FakeRequest[] = [];
  static behavior: Behavior = {};
  method = "";
  url = "";
  headers: Record<string, string> = {};
  body: unknown;
  status = 0;
  withCredentials = true;
  aborted = false;
  upload: {
    onprogress:
      ((event: { lengthComputable: boolean; loaded: number; total: number }) => void) | null;
  } = {
    onprogress: null,
  };
  onload: (() => void) | null = null;
  onerror: (() => void) | null = null;
  onabort: (() => void) | null = null;
  constructor() {
    FakeRequest.made.push(this);
  }
  open(method: string, url: string) {
    this.method = method;
    this.url = url;
  }
  setRequestHeader(name: string, value: string) {
    this.headers[name] = value;
  }
  abort() {
    this.aborted = true;
    this.onabort?.();
  }
  send(body: unknown) {
    this.body = body;
    const { status = 200, error, progress, switchAccount } = FakeRequest.behavior;
    queueMicrotask(() => {
      if (switchAccount) mocks.generation = 1;
      if (progress)
        this.upload.onprogress?.({
          lengthComputable: true,
          loaded: progress[0],
          total: progress[1],
        });
      if (this.aborted) return;
      if (error) return this.onerror?.();
      this.status = status;
      this.onload?.();
    });
  }
}

const started = {
  upload: { id: "up-1" },
  transfer: {
    url: "https://bucket.test/put",
    method: "PUT",
    headers: { "Content-Type": "text/plain", Host: "x", "X-Misty-Library-Upload-Token": "tok" },
  },
};

const calls = () =>
  mocks.spaceRequest.mock.calls.map(([path, init]) => ({
    path: path as string,
    method: (init as RequestInit | undefined)?.method ?? "GET",
    body: (init as RequestInit | undefined)?.body
      ? JSON.parse(String((init as RequestInit).body))
      : undefined,
    headers: (init as RequestInit | undefined)?.headers,
  }));

beforeEach(() => {
  mocks.spaceRequest.mockReset();
  mocks.spaceRequest.mockImplementation(async (path: string) => {
    if (path.endsWith("/uploads")) return started;
    if (path.endsWith("/finalize")) return { attachment: { id: "att-1" } };
    return undefined;
  });
  mocks.generation = 0;
  mocks.transitioning = false;
  mocks.token = "token-1";
  mocks.httpRequest.mockReset();
  FakeRequest.made = [];
  FakeRequest.behavior = {};
  vi.stubGlobal("XMLHttpRequest", FakeRequest);
  provideDirectSpaceCheck(() => false);
});

afterEach(() => {
  vi.unstubAllGlobals();
});

describe("uploading an attachment", () => {
  it("hashes the file, uploads it straight to storage and finalizes it", async () => {
    const stages: string[] = [];
    const progress: number[] = [];
    FakeRequest.behavior = { progress: [5, 10] };
    const result = await uploadLibraryBlob(
      "space-1",
      new Blob(["hello"], { type: "text/plain" }),
      "hi.txt",
      "attachment",
      {
        conversationId: "conv-1",
        onStage: (stage) => stages.push(stage),
        onProgress: (share) => progress.push(share),
      },
    );
    expect(result).toEqual({ attachment: { id: "att-1" } });
    expect(stages).toEqual(["hashing", "uploading", "finalizing"]);
    expect(progress).toEqual([0.5, 1]);
    const [start, finalize] = calls();
    expect(start).toMatchObject({
      path: "/spaces/space-1/library/uploads",
      method: "POST",
      body: {
        filename: "hi.txt",
        mime_type: "text/plain",
        byte_size: 5,
        purpose: "attachment",
        conversation_id: "conv-1",
        sha256: "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824",
      },
    });
    expect(finalize).toMatchObject({
      path: "/spaces/space-1/library/uploads/up-1/finalize",
      method: "POST",
      headers: { "X-Misty-Library-Upload-Token": "tok" },
    });
    const sent = FakeRequest.made[0]!;
    expect(sent).toMatchObject({
      method: "PUT",
      url: "https://bucket.test/put",
      withCredentials: false,
    });
    expect(sent.headers).toEqual({
      "Content-Type": "text/plain",
      "X-Misty-Library-Upload-Token": "tok",
    });
  });

  it("sends a direct message's attachment to the direct message", async () => {
    provideDirectSpaceCheck((spaceId) => spaceId === "dm-1");
    await uploadLibraryBlob("dm-1", new Blob(["x"]), "x.bin");
    expect(calls()[0]!.path).toBe("/dms/dm-1/attachments/uploads");
    expect(calls()[0]!.body.mime_type).toBe("application/octet-stream");
  });

  it("refuses an empty file and one too large for chat", async () => {
    await expect(uploadLibraryBlob("space-1", new Blob([]), "empty.txt")).rejects.toThrow(
      "empty.txt is empty.",
    );
    await expect(
      uploadLibraryBlob("space-1", new Blob([new Uint8Array(11 * 1024 * 1024)]), "big.bin"),
    ).rejects.toThrow("limited to 10 MB");
    expect(mocks.spaceRequest).not.toHaveBeenCalled();
  });

  it("gives the upload up on the server when the transfer fails", async () => {
    FakeRequest.behavior = { status: 403 };
    await expect(uploadLibraryBlob("space-1", new Blob(["x"]), "x.txt")).rejects.toThrow(
      "The direct R2 upload was blocked by the bucket CORS/preflight policy.",
    );
    await vi.waitFor(() =>
      expect(calls().map((call) => call.path)).toContain(
        "/spaces/space-1/library/uploads/up-1/abort",
      ),
    );
  });

  it("uses the finalize headers the server gives", async () => {
    mocks.spaceRequest.mockImplementation(async (path: string) => {
      if (path.endsWith("/uploads"))
        return {
          ...started,
          transfer: { url: "https://bucket.test/put", headers: {} },
          finalize: { headers: { "X-Final": "1" } },
        };
      return {};
    });
    await uploadLibraryBlob("space-1", new Blob(["x"]), "x.txt");
    expect(calls()[1]!.headers).toEqual({ "X-Final": "1" });
    expect(FakeRequest.made[0]!.method).toBe("PUT");
  });

  it("reads a file from disk before uploading it", async () => {
    const fetchMock = vi.fn(async () => new Response("abc"));
    vi.stubGlobal("fetch", fetchMock);
    const stages: string[] = [];
    await uploadLibraryPath("space-1", "/Users/me/pic.png", "attachment", {
      onStage: (stage) => stages.push(stage),
    });
    expect(fetchMock).toHaveBeenCalledWith("asset:///Users/me/pic.png", { signal: undefined });
    expect(calls()[0]!.body).toMatchObject({ filename: "pic.png", byte_size: 3 });
    expect(stages[0]).toBe("reading");
  });

  it("says when a file on disk can't be read", async () => {
    vi.stubGlobal(
      "fetch",
      vi.fn(async () => new Response(null, { status: 404 })),
    );
    await expect(uploadLibraryPath("space-1", "C:\\files\\gone.txt", "attachment")).rejects.toThrow(
      "Misty could not read gone.txt.",
    );
  });

  it("lets go of an attachment that was never sent", async () => {
    await discardUnsentAttachment("space-1", "up/1");
    expect(calls()[0]).toMatchObject({
      path: "/spaces/space-1/library/uploads/up%2F1/abort",
      method: "POST",
    });
    await spaceAttachmentsAPI.discardUnsentAttachment("space-1", "up-2");
    expect(calls()[1]!.path).toBe("/spaces/space-1/library/uploads/up-2/abort");
  });
});

describe("transferLibraryObject", () => {
  const file = new File(["data"], "data.txt");

  it("refuses an upload address that isn't https", async () => {
    await expect(
      transferLibraryObject({ url: "http://bucket.test", headers: {} }, file, 0),
    ).rejects.toThrow("didn't give a direct upload address");
  });

  it("says a network failure blocked the upload", async () => {
    FakeRequest.behavior = { error: true };
    await expect(
      transferLibraryObject({ url: "https://bucket.test", headers: {} }, file, 0),
    ).rejects.toThrow("blocked by the bucket CORS/preflight policy");
  });

  it("says the upload failed on another status", async () => {
    FakeRequest.behavior = { status: 500 };
    await expect(
      transferLibraryObject({ url: "https://bucket.test", headers: {} }, file, 0),
    ).rejects.toMatchObject({ status: 500, message: "The direct R2 upload failed." });
  });

  it("cancels when asked to, before or during the upload", async () => {
    const controller = new AbortController();
    controller.abort();
    await expect(
      transferLibraryObject({ url: "https://bucket.test", headers: {} }, file, 0, {
        signal: controller.signal,
      }),
    ).rejects.toMatchObject({ name: "AbortError" });
  });

  it("stops the upload when the account changes under it", async () => {
    FakeRequest.behavior = { progress: [1, 2], switchAccount: true };
    await expect(
      transferLibraryObject({ url: "https://bucket.test", headers: {} }, file, 0),
    ).rejects.toMatchObject({ name: "AbortError" });
  });

  it("spells bytes as hex", () => {
    expect(toHex(new Uint8Array([0, 15, 255]))).toBe("000fff");
  });
});

describe("protected downloads", () => {
  it("fetches a protected file with the person's token", async () => {
    mocks.httpRequest.mockResolvedValue(new Response("secret"));
    const blob = await fetchProtectedBlob("/spaces/s/avatar", { headers: { Accept: "image/png" } });
    expect(await blob.text()).toBe("secret");
    const [url, init] = mocks.httpRequest.mock.calls[0]! as [string, RequestInit];
    expect(url).toMatch(/\/v1\/spaces\/s\/avatar$/);
    const headers = new Headers(init.headers);
    expect(headers.get("Authorization")).toBe("Bearer token-1");
    expect(headers.get("Accept")).toBe("image/png");
    expect(init.credentials).toBe("include");
  });

  it("sends no token when signed out", async () => {
    mocks.token = null;
    mocks.httpRequest.mockResolvedValue(new Response("x"));
    await fetchProtectedBlob("/x");
    expect(
      new Headers((mocks.httpRequest.mock.calls[0]![1] as RequestInit).headers).has(
        "Authorization",
      ),
    ).toBe(false);
  });

  it("turns a refusal into a Space error with its message", async () => {
    mocks.httpRequest.mockResolvedValue(
      new Response(JSON.stringify({ code: "forbidden" }), { status: 403 }),
    );
    await expect(fetchProtectedBlob("/x")).rejects.toEqual(
      new SpaceRequestError("You no longer have access to this Space.", 403, "forbidden"),
    );
    mocks.httpRequest.mockResolvedValue(new Response("plain failure", { status: 500 }));
    await expect(fetchProtectedBlob("/x")).rejects.toMatchObject({
      status: 500,
      message: "plain failure",
    });
  });

  it("passes on a network failure", async () => {
    mocks.httpRequest.mockRejectedValue(new TypeError("offline"));
    await expect(fetchProtectedBlob("/x")).rejects.toThrow("offline");
  });

  it("saves a downloaded attachment under its name", async () => {
    mocks.httpRequest.mockResolvedValue(new Response("pdf"));
    const createUrl = vi.fn(() => "blob:1");
    vi.stubGlobal(
      "URL",
      Object.assign(URL, { createObjectURL: createUrl, revokeObjectURL: vi.fn() }),
    );
    const clicked: HTMLAnchorElement[] = [];
    const click = vi.spyOn(HTMLAnchorElement.prototype, "click").mockImplementation(function (
      this: HTMLAnchorElement,
    ) {
      clicked.push(this);
    });
    await spaceAttachmentsAPI.downloadAttachment("space-1", "att-1", "report.pdf");
    expect(mocks.httpRequest.mock.calls[0]![0]).toMatch(
      /\/v1\/spaces\/space-1\/attachments\/att-1\/download$/,
    );
    expect(clicked[0]!.download).toBe("report.pdf");
    expect(clicked[0]!.href).toBe("blob:1");
    click.mockRestore();
    await downloadProtectedFile("/y", "y.txt").catch(() => undefined);
  });

  it("fetches an attachment's content", async () => {
    mocks.httpRequest.mockResolvedValue(new Response("body"));
    await expect(
      (await spaceAttachmentsAPI.attachmentContent("space-1", "a")).text(),
    ).resolves.toBe("body");
  });
});
