import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const net = vi.hoisted(() => ({
  base: "https://misty.test/api",
  generation: 0,
  token: "tok" as string | null,
  http: vi.fn(),
  other: vi.fn(),
  cached: vi.fn(),
  invalid: vi.fn(),
}));

vi.mock("@/api/client/http", () => ({ httpRequest: net.http }));
vi.mock("@/api/client/cookie_session", () => ({ otherServerFetch: net.other }));
vi.mock("@/api/cache/cached_request", () => ({ cachedRequest: net.cached }));
vi.mock("@/api/deployment/api", () => ({ resolveAPIBase: async () => net.base }));
vi.mock("@/api/client/session", () => ({
  readAPIAuthToken: async () => net.token,
  readAPISessionGeneration: () => net.generation,
  notifyAPISessionInvalid: net.invalid,
}));
vi.mock("@/shared/platform/desktop_os", () => ({ desktopOs: () => "macos" }));

import { useUserStore } from "@/features/account/sessions/use_user_store";
import { AccountAPIError, accountAPI, isAccountUnauthorizedError } from "./api";
import { errorMessage, parseResponse } from "./responses";

const json = (body: unknown, status = 200) =>
  new Response(JSON.stringify(body), {
    status,
    headers: { "Content-Type": "application/json" },
  });

const sent = (call = 0) => {
  const [url, init] = net.http.mock.calls[call]! as [string, RequestInit];
  return { url, init, headers: init.headers as Headers };
};

describe("talking to the account's server", () => {
  beforeEach(() => {
    net.base = "https://misty.test/api";
    net.generation = 0;
    net.token = "tok";
    net.http.mockReset();
    net.other.mockReset();
    net.cached.mockReset();
    net.invalid.mockReset();
    useUserStore.getState().setMe({ id: "u1", username: "ana" } as never);
  });
  afterEach(() => useUserStore.getState().clear());

  it("signs in without a token and sends the account's token elsewhere", async () => {
    net.http.mockResolvedValueOnce(json({ token: "new" }));
    await accountAPI.signIn("a@b.c", "pw");
    const login = sent(0);
    expect(login.url).toBe("https://misty.test/api/login");
    expect(login.init).toMatchObject({ method: "POST", credentials: "include" });
    expect(JSON.parse(login.init.body as string)).toEqual({ email: "a@b.c", password: "pw" });
    expect(login.headers.get("Authorization")).toBeNull();
    expect(login.headers.get("X-Misty-Platform")).toBe("macos");

    net.http.mockResolvedValueOnce(json({ username: "anna" }));
    await expect(accountAPI.updateUsername("anna")).resolves.toEqual({ username: "anna" });
    expect(sent(1).headers.get("Authorization")).toBe("Bearer tok");
    expect(sent(1).init.method).toBe("PUT");
  });

  it("sends a password reset's token only when there is one", async () => {
    net.http.mockImplementation(async () => json({ status: "ok" }));
    await accountAPI.changePassword("old", "new");
    await accountAPI.changePassword("old", "new", "reset-1");
    expect(JSON.parse(sent(0).init.body as string)).toEqual({
      current_password: "old",
      new_password: "new",
    });
    expect(JSON.parse(sent(1).init.body as string)).toMatchObject({ reset_token: "reset-1" });
  });

  it("finishes a Google sign-in with its completion code when given", async () => {
    net.http.mockImplementation(async () => json({ status: "pending" }));
    await accountAPI.completeGoogle("flow");
    await accountAPI.completeGoogle("flow", undefined, "code-9");
    expect(JSON.parse(sent(0).init.body as string)).toEqual({ flow_token: "flow" });
    expect(JSON.parse(sent(1).init.body as string)).toEqual({
      flow_token: "flow",
      completion_code: "code-9",
    });
  });

  it("says the session ended when a signed-in request comes back unauthorized without a token", async () => {
    net.token = null;
    net.http.mockResolvedValueOnce(json({ error: "unauthorized" }, 401));
    const failure = await accountAPI.me().catch((error: unknown) => error);
    expect(isAccountUnauthorizedError(failure)).toBe(true);
    expect((failure as Error).message).toBe("unauthorized");
    expect(net.invalid).toHaveBeenCalled();
  });

  it("explains a server that couldn't be reached or isn't set", async () => {
    net.http.mockRejectedValueOnce(new Error("offline"));
    await expect(accountAPI.serverAlerts()).rejects.toThrow(
      "Could not reach Misty server at https://misty.test/api. offline",
    );
    net.base = "";
    await expect(accountAPI.logout()).rejects.toThrow("Misty server URL is not configured.");
  });

  it("drops an answer that arrives after the person switched accounts", async () => {
    net.http.mockImplementationOnce(async () => {
      net.generation = 1;
      return json({ id: "u1" });
    });
    await expect(accountAPI.me()).rejects.toThrow("The active Misty account changed");
  });

  it("uploads, fetches and removes the account's picture and banner", async () => {
    net.http.mockResolvedValueOnce(json({ avatar_version: 3 }));
    await expect(accountAPI.uploadAvatar(new Blob(["png"]))).resolves.toEqual({
      avatar_version: 3,
    });
    expect(sent(0).url).toBe("https://misty.test/api/me/avatar");
    expect(sent(0).headers.get("Content-Type")).toBe("image/png");

    net.http.mockResolvedValueOnce(new Response("pic"));
    await expect((await accountAPI.avatar()).text()).resolves.toBe("pic");

    net.http.mockResolvedValueOnce(json({ banner_version: 2 }));
    await expect(accountAPI.uploadBanner(new Blob(["b"]))).resolves.toEqual({ banner_version: 2 });
    expect(sent(2).url).toBe("https://misty.test/api/me/banner");

    net.http.mockResolvedValueOnce(json({ banner_version: 0 }));
    await expect(accountAPI.removeBanner()).resolves.toEqual({ banner_version: 0 });
    net.http.mockResolvedValueOnce(new Response("b"));
    await accountAPI.banner();
    net.http.mockResolvedValueOnce(json({ avatar_version: 0 }));
    await expect(accountAPI.removeAvatar()).resolves.toEqual({ avatar_version: 0 });

    net.http.mockResolvedValueOnce(new Response("Too big", { status: 413 }));
    await expect(accountAPI.uploadAvatar(new Blob(["x"]))).rejects.toMatchObject({
      message: "Too big",
      status: 413,
    });
    net.http.mockResolvedValueOnce(new Response("", { status: 500 }));
    await expect(accountAPI.avatar()).rejects.toThrow("Profile image request failed (500).");
  });

  it("keeps the outline the server saved on the shown account", async () => {
    net.http.mockResolvedValueOnce(json({ avatar_decoration: { outline: "#123456" } }));
    await expect(accountAPI.setAvatarDecoration({ outline: "#123456" })).resolves.toEqual({
      outline: "#123456",
    });
    expect(useUserStore.getState().me?.avatar_decoration).toEqual({ outline: "#123456" });
  });

  it("redeems a setup key on another server", async () => {
    net.other.mockResolvedValueOnce(json({ token: "t" }));
    await expect(accountAPI.redeemSetupKeyOn("https://other.test", "KEY")).resolves.toEqual({
      token: "t",
    });
    const [url, init] = net.other.mock.calls[0]! as [string, RequestInit];
    expect(url).toBe("https://other.test/setup-keys/redeem");
    expect(JSON.parse(init.body as string)).toEqual({ setup_key: "KEY" });
  });

  it("reads the account through the cache, with this client's headers", async () => {
    net.cached.mockResolvedValueOnce({ id: "u1" });
    const onCached = vi.fn();
    await accountAPI.meCached(onCached);
    const [path, options] = net.cached.mock.calls[0]!;
    expect(path).toBe("/me");
    expect(options.onCached).toBe(onCached);
    expect((options.init.headers as Headers).get("X-Misty-Platform")).toBe("macos");
  });
});

describe("reading the server's answers", () => {
  const read = (response: Response) => parseResponse(response, "GET", "/me", "https://x/me");

  it("reads JSON, empty JSON and plain text", async () => {
    await expect(read(json({ ok: 1 }))).resolves.toEqual({ ok: 1 });
    await expect(
      read(new Response("  ", { headers: { "Content-Type": "application/json" } })),
    ).resolves.toBeNull();
    await expect(read(new Response("hello"))).resolves.toBe("hello");
  });

  it("takes the first JSON value from a reply with something after it", async () => {
    const reply = new Response('noise {"a":"}{","b":[1]} trailing', {
      headers: { "Content-Type": "application/json" },
    });
    await expect(read(reply)).resolves.toEqual({ a: "}{", b: [1] });
  });

  it("says when the JSON can't be read at all", async () => {
    const reply = new Response("not json", {
      status: 502,
      headers: { "Content-Type": "application/json" },
    });
    await expect(read(reply)).rejects.toThrow(
      /Misty server returned malformed JSON for GET \/me: not json/,
    );
  });

  it("explains a failure with the server's limit, message, error or status", async () => {
    await expect(read(json({ code: "device_limit_reached" }, 403))).rejects.toThrow(
      /as many signed-in sessions/,
    );
    await expect(read(json({ message: "Nope" }, 400))).rejects.toThrow("Nope");
    await expect(read(json({ error: "Bad" }, 400))).rejects.toThrow("Bad");
    await expect(read(new Response(" Down ", { status: 503 }))).rejects.toThrow("Down");
    const failure = await read(json({}, 500)).catch((error: unknown) => error);
    expect(failure).toBeInstanceOf(AccountAPIError);
    expect((failure as Error).message).toBe("GET https://x/me failed: 500 HTTP error");
  });

  it("names a failure in words whatever was thrown", () => {
    expect(errorMessage(new Error("x"))).toBe("x");
    expect(errorMessage("y")).toBe("y");
    expect(errorMessage(3)).toBe("Network request failed.");
  });
});
