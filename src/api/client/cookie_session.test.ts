import { beforeEach, describe, expect, it, vi } from "vitest";

const native = vi.hoisted(() => ({ enabled: false, fetch: vi.fn(), invoke: vi.fn() }));
vi.mock("./native_account_fetch", () => ({ nativeAccountFetch: native.fetch }));
vi.mock("@tauri-apps/api/core", () => ({ invoke: native.invoke }));

vi.mock("@/api/deployment/api", () => ({
  resolveAPIBase: async () => "https://misty.example/v1",
  resolveHostedAPIBase: () => "https://misty.example/v1",
}));
vi.mock("@/shared/platform/tauri", () => ({ hasTauriInternals: () => native.enabled }));

describe("JWT cookie transport", () => {
  beforeEach(() => {
    vi.restoreAllMocks();
    vi.resetModules();
    native.enabled = false;
    native.fetch.mockReset();
    native.invoke.mockReset().mockResolvedValue("account-a");
  });

  it("uses the same native cookie jar for desktop login, /me, refresh, and retry", async () => {
    native.enabled = true;
    const browserFetch = vi
      .spyOn(globalThis, "fetch")
      .mockRejectedValue(new Error("Account request bypassed native cookies"));
    let refreshed = false;
    native.fetch.mockImplementation(async (url) => {
      const path = new URL(String(url)).pathname;
      if (path.endsWith("/auth/refresh")) refreshed = true;
      return new Response(null, { status: path.endsWith("/login") || refreshed ? 204 : 401 });
    });
    const { cookieSessionFetch } = await import("./cookie_session");
    await cookieSessionFetch("https://misty.example/v1/login", { method: "POST", body: "{}" });
    expect((await cookieSessionFetch("https://misty.example/v1/me", {})).status).toBe(204);
    expect(native.fetch.mock.calls.map(([url]) => url)).toEqual([
      "https://misty.example/v1/login",
      "https://misty.example/v1/me",
      "https://misty.example/v1/me",
      "https://misty.example/v1/auth/refresh",
      "https://misty.example/v1/me",
    ]);
    expect(browserFetch).not.toHaveBeenCalled();
    expect(native.invoke).toHaveBeenCalledWith("auth_session_capture", {
      apiBase: "https://misty.example/v1",
      accountId: null,
    });
  });

  it("blocks rejected cookie generations locally but permits login and independent credentials", async () => {
    const fetch = vi
      .spyOn(globalThis, "fetch")
      .mockImplementation(async () => new Response(null, { status: 401 }));
    const { cookieSessionFetch } = await import("./cookie_session");
    const url = "https://misty.example/v1/settings/preferences";
    expect((await cookieSessionFetch(url, {})).status).toBe(401);
    expect(fetch).toHaveBeenCalledTimes(3);
    expect((await cookieSessionFetch(url, {})).status).toBe(401);
    expect((await cookieSessionFetch("https://misty.example/v1/me", {})).status).toBe(401);
    expect(fetch).toHaveBeenCalledTimes(3);
    await cookieSessionFetch(url, { headers: { Authorization: "Bearer device-credential" } });
    expect(fetch).toHaveBeenCalledTimes(4);
    fetch.mockImplementation(async () => new Response(null, { status: 204 }));
    await cookieSessionFetch("https://misty.example/v1/login", { method: "POST", body: "{}" });
    expect((await cookieSessionFetch(url, {})).status).toBe(204);
    expect(fetch).toHaveBeenCalledTimes(6);
  });

  it("clears a rejected generation after another window establishes cookies", async () => {
    const channels: TestChannel[] = [];
    class TestChannel {
      onmessage?: (event: { data: string }) => void;
      constructor() {
        channels.push(this);
      }
      postMessage(data: string) {
        for (const channel of channels) if (channel !== this) channel.onmessage?.({ data });
      }
    }
    vi.stubGlobal("BroadcastChannel", TestChannel);
    try {
      const fetch = vi
        .spyOn(globalThis, "fetch")
        .mockImplementation(async () => new Response(null, { status: 401 }));
      const first = await import("./cookie_session");
      const base = "https://misty.example/v1";
      await first.cookieSessionFetch(`${base}/me`, {});
      expect(fetch).toHaveBeenCalledTimes(3);
      vi.resetModules();
      const second = await import("./cookie_session");
      fetch.mockImplementation(async () => new Response(null, { status: 204 }));
      await second.cookieSessionFetch(`${base}/login`, { method: "POST" });
      expect((await first.cookieSessionFetch(`${base}/me`, {})).status).toBe(204);
      expect(fetch).toHaveBeenCalledTimes(5);
    } finally {
      vi.unstubAllGlobals();
    }
  });

  it("answers account requests locally while signed out, without refreshing", async () => {
    native.enabled = true;
    native.fetch.mockImplementation(async () => new Response(null, { status: 204 }));
    const { configureAPISession } = await import("./session");
    configureAPISession({
      isTransitioning: () => false,
      readGeneration: () => 0,
      readToken: async () => null,
      isSignedOut: () => true,
    });
    const { cookieSessionFetch } = await import("./cookie_session");

    const spaces = await cookieSessionFetch("https://misty.example/v1/spaces", {});
    expect(spaces.status).toBe(401);
    await cookieSessionFetch("https://misty.example/v1/login", { method: "POST", body: "{}" });
    await cookieSessionFetch("https://misty.example/v1/setup-keys/redeem", {
      method: "POST",
      body: "{}",
    });
    expect(native.fetch.mock.calls.map(([url]) => url)).toEqual([
      "https://misty.example/v1/login",
      "https://misty.example/v1/setup-keys/redeem",
    ]);
  });

  it("keeps desktop scoped credentials and anonymous requests outside the native account jar", async () => {
    native.enabled = true;
    const browserFetch = vi
      .spyOn(globalThis, "fetch")
      .mockImplementation(async () => new Response(null, { status: 401 }));
    const { cookieSessionFetch } = await import("./cookie_session");
    await cookieSessionFetch("https://misty.example/v1/spaces", {
      credentials: "omit",
      headers: { Authorization: "Bearer app-token" },
    });
    await cookieSessionFetch("https://misty.example/v1/instance", { credentials: "omit" });
    await cookieSessionFetch("https://misty.example/v1/scoped", {
      headers: { Authorization: "Bearer app-token" },
    });
    await cookieSessionFetch("https://files.example/download", {});
    expect(browserFetch).toHaveBeenCalledTimes(4);
    expect(native.fetch).not.toHaveBeenCalled();
  });

  it("allows Google begin and completion while signed out without refreshing another session", async () => {
    native.enabled = true;
    native.fetch.mockImplementation(async () => new Response(null, { status: 202 }));
    const { configureAPISession } = await import("./session");
    configureAPISession({
      isTransitioning: () => false,
      readGeneration: () => 0,
      readToken: async () => null,
      isSignedOut: () => true,
    });
    const { cookieSessionFetch } = await import("./cookie_session");
    await cookieSessionFetch("https://misty.example/v1/auth/google", { method: "GET" });
    await cookieSessionFetch("https://misty.example/v1/auth/google", {
      method: "POST",
      body: "{}",
    });
    await cookieSessionFetch("https://misty.example/v1/auth/google/complete", {
      method: "POST",
      body: JSON.stringify({ flow_token: "secret" }),
    });
    expect(native.fetch.mock.calls.map(([url]) => url)).toEqual([
      "https://misty.example/v1/auth/google",
      "https://misty.example/v1/auth/google",
      "https://misty.example/v1/auth/google/complete",
    ]);
    for (const [, options] of native.fetch.mock.calls)
      expect(new Headers(options.headers).get("X-Misty-CSRF")).toBe("1");
  });

  it("shares a refresh across simultaneous expired requests without exposing tokens", async () => {
    let finish!: (response: Response) => void;
    let refreshed = false;
    const fetch = vi.spyOn(globalThis, "fetch").mockImplementation(async (url) => {
      if (String(url).endsWith("/auth/refresh"))
        return new Promise<Response>((resolve) => {
          finish = resolve;
        });
      return new Response(null, { status: refreshed ? 204 : 401 });
    });
    const { cookieSessionFetch } = await import("./cookie_session");
    const first = cookieSessionFetch("https://misty.example/v1/me", {});
    const second = cookieSessionFetch("https://misty.example/v1/spaces", {});
    await vi.waitFor(() => expect(finish).toBeTypeOf("function"));
    refreshed = true;
    finish(new Response(null, { status: 204 }));
    expect((await Promise.all([first, second])).map((response) => response.status)).toEqual([
      204, 204,
    ]);
    expect(fetch.mock.calls.filter(([url]) => String(url).endsWith("/auth/refresh"))).toHaveLength(
      1,
    );
    for (const [, options] of fetch.mock.calls) {
      expect(options?.credentials).toBe("include");
      expect(new Headers(options?.headers).get("X-Misty-CSRF")).toBe("1");
      expect(new Headers(options?.headers).has("Authorization")).toBe(false);
    }
  });

  it("does not refresh scoped app credentials or third-party requests", async () => {
    const fetch = vi
      .spyOn(globalThis, "fetch")
      .mockImplementation(async () => new Response(null, { status: 401 }));
    const { cookieSessionFetch } = await import("./cookie_session");
    await cookieSessionFetch("https://misty.example/v1/spaces", {
      credentials: "omit",
      headers: { Authorization: "Bearer app-token" },
    });
    await cookieSessionFetch("https://files.example/download", {});
    expect(fetch).toHaveBeenCalledTimes(2);
    expect(new Headers(fetch.mock.calls[1][1]?.headers).has("X-Misty-CSRF")).toBe(false);
  });

  it("does not treat a refresh outage as a revoked session", async () => {
    vi.spyOn(globalThis, "fetch")
      .mockResolvedValueOnce(new Response(null, { status: 401 }))
      .mockResolvedValueOnce(new Response(null, { status: 401 }))
      .mockResolvedValueOnce(new Response(null, { status: 503 }));
    const { cookieSessionFetch } = await import("./cookie_session");
    await expect(cookieSessionFetch("https://misty.example/v1/me", {})).rejects.toThrow(
      "temporarily unavailable",
    );
  });

  it("does not repeat a rejected refresh until a new login establishes cookies", async () => {
    const fetch = vi
      .spyOn(globalThis, "fetch")
      .mockImplementation(
        async (url) => new Response(null, { status: String(url).endsWith("/login") ? 204 : 401 }),
      );
    const { cookieSessionFetch } = await import("./cookie_session");
    await cookieSessionFetch("https://misty.example/v1/me", {});
    await cookieSessionFetch("https://misty.example/v1/me/avatar", { method: "PUT" });
    expect(fetch.mock.calls.filter(([url]) => String(url).endsWith("/auth/refresh"))).toHaveLength(
      1,
    );
    await cookieSessionFetch("https://misty.example/v1/login", { method: "POST" });
    await cookieSessionFetch("https://misty.example/v1/me", {});
    expect(fetch.mock.calls.filter(([url]) => String(url).endsWith("/auth/refresh"))).toHaveLength(
      2,
    );
  });

  it("reuses a refresh for a delayed 401 even when both complete in the same millisecond", async () => {
    vi.spyOn(Date, "now").mockReturnValue(1000);
    let finishLate!: (response: Response) => void;
    let refreshed = false;
    const fetch = vi.spyOn(globalThis, "fetch").mockImplementation(async (url) => {
      if (String(url).endsWith("/auth/refresh")) {
        refreshed = true;
        return new Response(null, { status: 204 });
      }
      if (String(url).endsWith("/spaces") && !refreshed) {
        return new Promise<Response>((resolve) => {
          finishLate = resolve;
        });
      }
      return new Response(null, { status: refreshed ? 204 : 401 });
    });
    const { cookieSessionFetch } = await import("./cookie_session");
    const late = cookieSessionFetch("https://misty.example/v1/spaces", {});
    await vi.waitFor(() => expect(finishLate).toBeTypeOf("function"));
    await cookieSessionFetch("https://misty.example/v1/me", {});
    finishLate(new Response(null, { status: 401 }));
    expect((await late).status).toBe(204);
    expect(fetch.mock.calls.filter(([url]) => String(url).endsWith("/auth/refresh"))).toHaveLength(
      1,
    );
  });

  it("never refreshes a late response after the account has switched", async () => {
    let generation = 0;
    const session = await import("./session");
    session.configureAPISession({
      readGeneration: () => generation,
      isTransitioning: () => false,
      readToken: async () => null,
    });
    let finish!: (response: Response) => void;
    const fetch = vi.spyOn(globalThis, "fetch").mockImplementation(
      () =>
        new Promise<Response>((resolve) => {
          finish = resolve;
        }),
    );
    const { cookieSessionFetch } = await import("./cookie_session");
    const pending = cookieSessionFetch("https://misty.example/v1/me", {});
    await vi.waitFor(() => expect(finish).toBeTypeOf("function"));
    generation++;
    finish(new Response(null, { status: 401 }));
    await expect(pending).rejects.toThrow("account changed");
    expect(fetch).toHaveBeenCalledTimes(1);
  });

  it("does not retry a mutation under a different account after refresh", async () => {
    let generation = 0;
    const session = await import("./session");
    session.configureAPISession({
      readGeneration: () => generation,
      isTransitioning: () => false,
      readToken: async () => null,
    });
    const fetch = vi.spyOn(globalThis, "fetch").mockImplementation(async (url) => {
      if (String(url).endsWith("/auth/refresh")) {
        generation++;
        return new Response(null, { status: 204 });
      }
      return new Response(null, { status: 401 });
    });
    const { cookieSessionFetch } = await import("./cookie_session");
    await expect(
      cookieSessionFetch("https://misty.example/v1/spaces", { method: "POST", body: "{}" }),
    ).rejects.toThrow("account changed");
    expect(fetch).toHaveBeenCalledTimes(3);
  });

  it("rechecks cookies shared by separate tabs before rotating them again", async () => {
    let queue = Promise.resolve();
    vi.stubGlobal("navigator", {
      locks: {
        request: (_name: string, operation: () => Promise<unknown>) => {
          const next = queue.then(operation);
          queue = next.then(
            () => undefined,
            () => undefined,
          );
          return next;
        },
      },
    });
    try {
      const firstTab = await import("./cookie_session");
      vi.resetModules();
      const secondTab = await import("./cookie_session");
      let refreshed = false;
      let finishLate!: (response: Response) => void;
      const fetch = vi.spyOn(globalThis, "fetch").mockImplementation(async (url) => {
        if (String(url).endsWith("/auth/refresh")) {
          refreshed = true;
          return new Response(null, { status: 204 });
        }
        if (String(url).endsWith("/spaces") && !refreshed) {
          return new Promise<Response>((resolve) => {
            finishLate = resolve;
          });
        }
        return new Response(null, { status: refreshed ? 204 : 401 });
      });
      const late = secondTab.cookieSessionFetch("https://misty.example/v1/spaces", {});
      await vi.waitFor(() => expect(finishLate).toBeTypeOf("function"));
      expect((await firstTab.cookieSessionFetch("https://misty.example/v1/me", {})).status).toBe(
        204,
      );
      finishLate(new Response(null, { status: 401 }));
      expect((await late).status).toBe(204);
      expect(
        fetch.mock.calls.filter(([url]) => String(url).endsWith("/auth/refresh")),
      ).toHaveLength(1);
    } finally {
      vi.unstubAllGlobals();
    }
  });

  it("does not rotate valid account cookies for a resource-specific 401", async () => {
    const fetch = vi
      .spyOn(globalThis, "fetch")
      .mockImplementation(
        async (url) => new Response(null, { status: String(url).endsWith("/me") ? 204 : 401 }),
      );
    const { cookieSessionFetch } = await import("./cookie_session");
    expect((await cookieSessionFetch("https://misty.example/v1/resource", {})).status).toBe(401);
    expect(fetch.mock.calls.some(([url]) => String(url).endsWith("/auth/refresh"))).toBe(false);
  });
});

describe("browser DPoP proofs", () => {
  beforeEach(() => {
    vi.restoreAllMocks();
    vi.resetModules();
    native.enabled = false;
  });

  const claimsOf = (init: RequestInit | undefined) => {
    const proof = new Headers(init?.headers).get("DPoP") ?? "";
    const part = proof.split(".")[1].replace(/-/g, "+").replace(/_/g, "/");
    return JSON.parse(atob(part + "=".repeat((4 - (part.length % 4)) % 4))) as {
      htm: string;
      htu: string;
      nonce?: string;
    };
  };

  it("signs every account request and retries once with the server's nonce", async () => {
    const fetch = vi
      .spyOn(globalThis, "fetch")
      .mockResolvedValueOnce(
        new Response(null, {
          status: 401,
          headers: { "WWW-Authenticate": 'DPoP error="use_dpop_nonce"', "DPoP-Nonce": "fresh" },
        }),
      )
      .mockResolvedValue(new Response(null, { status: 204 }));
    const { cookieSessionFetch } = await import("./cookie_session");
    const response = await cookieSessionFetch("https://misty.example/v1/me?full=1", {});
    expect(response.status).toBe(204);
    expect(fetch).toHaveBeenCalledTimes(2);
    expect(claimsOf(fetch.mock.calls[0][1])).toMatchObject({
      htm: "GET",
      htu: "https://misty.example/v1/me",
    });
    expect(claimsOf(fetch.mock.calls[0][1]).nonce).toBeUndefined();
    expect(claimsOf(fetch.mock.calls[1][1]).nonce).toBe("fresh");
  });

  it("starts a sign-in with a new key and keeps it for the session", async () => {
    const fetch = vi
      .spyOn(globalThis, "fetch")
      .mockImplementation(async () => new Response(null, { status: 204 }));
    const { cookieSessionFetch } = await import("./cookie_session");
    const keyOf = (index: number) =>
      JSON.stringify(
        JSON.parse(
          atob(
            (new Headers(fetch.mock.calls[index][1]?.headers).get("DPoP") ?? "")
              .split(".")[0]
              .replace(/-/g, "+")
              .replace(/_/g, "/"),
          ),
        ).jwk,
      );
    await cookieSessionFetch("https://misty.example/v1/me", {});
    await cookieSessionFetch("https://misty.example/v1/login", { method: "POST", body: "{}" });
    await cookieSessionFetch("https://misty.example/v1/me", {});
    expect(keyOf(1)).not.toBe(keyOf(0));
    expect(keyOf(2)).toBe(keyOf(1));
    expect(claimsOf(fetch.mock.calls[1][1]).htm).toBe("POST");
  });
});
