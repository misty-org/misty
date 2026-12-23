import { beforeEach, describe, expect, it, vi } from "vitest";
import { deviceSignInAPI } from "./device_sign_in_api";

const mocks = vi.hoisted(() => ({
  apiRequest: vi.fn(),
  apiResponse: vi.fn(),
}));

vi.mock("@/api/client/request", () => ({
  apiRequest: mocks.apiRequest,
  apiResponse: mocks.apiResponse,
}));

function sseStream(chunks: string[]): Response {
  const encoder = new TextEncoder();
  let index = 0;
  const body = new ReadableStream<Uint8Array>({
    pull(controller) {
      if (index < chunks.length) {
        controller.enqueue(encoder.encode(chunks[index++]));
      } else {
        controller.close();
      }
    },
  });
  return new Response(body, {
    status: 200,
    headers: { "Content-Type": "text/event-stream" },
  });
}

beforeEach(() => {
  vi.clearAllMocks();
});

describe("deviceSignInAPI", () => {
  it("starts a mobile device sign-in session", async () => {
    mocks.apiRequest.mockResolvedValue({
      id: "dsi_123",
      user_code: "BCDF-GHJK",
      verification_url: "misty://device?code=BCDF-GHJK",
      expires_in: 600,
    });

    const started = await deviceSignInAPI.start({ name: "iPhone", client: "mobile" });
    expect(started.user_code).toBe("BCDF-GHJK");
    expect(mocks.apiRequest).toHaveBeenCalledWith("/auth/device", {
      method: "POST",
      body: JSON.stringify({ name: "iPhone", client: "mobile" }),
    });
  });

  it("streams SSE keep-alives and resolves on approved", async () => {
    mocks.apiResponse.mockResolvedValue(
      sseStream([
        ": keep-alive\n\n",
        'event: approved\ndata: {"session_id":"ses_1","expires_in":300}\n\n',
      ]),
    );

    const result = await deviceSignInAPI.wait("dsi_123");
    expect(result).toEqual({ status: "approved", session_id: "ses_1", expires_in: 300 });
  });

  it("resolves refused and expired events", async () => {
    mocks.apiResponse.mockResolvedValueOnce(sseStream(["event: refused\ndata: {}\n\n"]));
    expect(await deviceSignInAPI.wait("dsi_1")).toEqual({ status: "refused" });

    mocks.apiResponse.mockResolvedValueOnce(sseStream(["event: expired\ndata: {}\n\n"]));
    expect(await deviceSignInAPI.wait("dsi_2")).toEqual({ status: "expired" });
  });
});
