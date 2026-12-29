import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({
  saveAccountAuthToken: vi.fn(),
  invoke: vi.fn<(command: string, args?: unknown) => Promise<unknown>>(async () => undefined),
  nativeFetch: vi.fn<typeof fetch>(),
}));
vi.mock("@/api/client/native_account_fetch", () => ({ nativeAccountFetch: mocks.nativeFetch }));
vi.mock("./use_auth_token_store", () => ({ saveAccountAuthToken: mocks.saveAccountAuthToken }));
vi.mock("@/api/client/session", () => ({
  readAPIAuthToken: async () => null,
  readAPISessionGeneration: () => 0,
  notifyAPISessionInvalid: vi.fn(),
  isAPISignedOut: () => false,
}));
vi.mock("@/api/deployment/api", () => ({
  resolveAPIBase: async () => "https://misty.example/v1",
  resolveHostedAPIBase: () => "https://misty.example/v1",
}));
vi.mock("@tauri-apps/api/core", () => ({ invoke: mocks.invoke }));
vi.mock("@/shared/platform/tauri", () => import("@/tests/mocks/tauri_host"));

const json = (body: unknown, status = 200) =>
  new Response(JSON.stringify(body), { status, headers: { "Content-Type": "application/json" } });

type Route = (body: Record<string, unknown>) => Response | Promise<Response>;
function serve(routes: Record<string, Route>) {
  mocks.nativeFetch.mockImplementation(async (url, options) => {
    const path = String(url).replace("https://misty.example/v1", "");
    const route = routes[`${options?.method ?? "GET"} ${path}`];
    if (!route) return new Response("not found", { status: 404 });
    return route(options?.body ? JSON.parse(String(options.body)) : {});
  });
}

const paths = () =>
  mocks.nativeFetch.mock.calls.map(([url]) => String(url).replace("https://misty.example/v1", ""));

beforeEach(() => {
  vi.clearAllMocks();
  vi.resetModules();
  mocks.nativeFetch.mockReset();
});

afterEach(() => vi.useRealTimers());

describe("making an account", () => {
  it("refuses a weak password before asking the server", async () => {
    const account = await import("./use_account_store");
    await expect(account.accountRegister("ada", "ada@x.test", "short")).rejects.toThrow(
      "Use at least 8 characters.",
    );
    await expect(account.accountRegister("ada", "ada@x.test", "alllowercase")).rejects.toThrow(
      "Include a special character.",
    );
    expect(mocks.nativeFetch).not.toHaveBeenCalled();
  });

  it("signs straight in when the server needs no email confirmation", async () => {
    serve({
      "POST /register": () => json({ user_id: "u1", username: "ada", email: "ada@x.test" }),
    });
    const account = await import("./use_account_store");
    await expect(account.accountRegister("ada", "ada@x.test", "good pass!")).resolves.toMatchObject(
      {
        id: "u1",
      },
    );
    expect(mocks.saveAccountAuthToken).toHaveBeenCalledWith("cookie-session:u1", expect.anything());
  });

  it("makes the owner's account with the one-time code, and signs it in", async () => {
    serve({
      "POST /auth/owner-code": (body) => {
        expect(body).toEqual({
          code: "ABCD-EFGH",
          username: "ada",
          email: "ada@x.test",
          password: "good pass!",
        });
        return json({ user_id: "u1", username: "ada", email: "ada@x.test" });
      },
    });
    const account = await import("./use_account_store");
    await expect(
      account.accountClaimWithOwnerCode({
        code: "ABCD-EFGH",
        username: "ada",
        email: "ada@x.test",
        password: "good pass!",
      }),
    ).resolves.toMatchObject({ id: "u1" });
    expect(mocks.saveAccountAuthToken).toHaveBeenCalledWith("cookie-session:u1", expect.anything());
  });

  it.each([
    [{ google_sign_in: false, has_owner: true }, false],
    [{ google_sign_in: true, has_owner: true }, true],
    [{}, true],
  ])("offers Google only where the server has it: %j", async (capabilities, enabled) => {
    serve({ "GET /server/capabilities": () => json(capabilities) });
    const { accountAPI } = await import("@/features/account/api/api");
    await expect(accountAPI.googleAvailable()).resolves.toEqual({ enabled });
  });

  it("says to check email when the server asks for confirmation, then waits for it", async () => {
    vi.useFakeTimers();
    let checks = 0;
    serve({
      "POST /register": () => json({ status: "confirm_email" }),
      "POST /login": (body) => {
        expect(body.waiting).toBe(true);
        checks += 1;
        return checks < 2 ? json({ status: "confirm_email" }) : json({ status: "confirmed" });
      },
    });
    const account = await import("./use_account_store");
    await expect(account.accountRegister("ada", "ada@x.test", "good pass!")).rejects.toThrow(
      "Check your email to finish creating your account.",
    );
    const waiting = account.accountWaitForConfirmation(
      "ada@x.test",
      "good pass!",
      new AbortController().signal,
    );
    await vi.advanceTimersByTimeAsync(6000);
    await vi.advanceTimersByTimeAsync(6000);
    await expect(waiting).resolves.toBeUndefined();
    expect(checks).toBe(2);
  });

  it("stops waiting for confirmation when the person goes back", async () => {
    vi.useFakeTimers();
    const account = await import("./use_account_store");
    const controller = new AbortController();
    const waiting = account.accountWaitForConfirmation("a@x.test", "p", controller.signal);
    controller.abort(new Error("Went back"));
    await expect(waiting).rejects.toThrow("Went back");
  });

  it("gives up waiting when the password stops working", async () => {
    vi.useFakeTimers();
    serve({ "POST /login": () => new Response("invalid credentials", { status: 401 }) });
    const account = await import("./use_account_store");
    const waiting = account.accountWaitForConfirmation(
      "a@x.test",
      "p",
      new AbortController().signal,
    );
    const failed = expect(waiting).rejects.toMatchObject({ status: 401 });
    await vi.advanceTimersByTimeAsync(6000);
    await failed;
  });
});

describe("signing out", () => {
  it("forgets the account's cached data and cookies even when the server can't be reached", async () => {
    mocks.nativeFetch.mockRejectedValue(new Error("offline"));
    const account = await import("./use_account_store");
    await expect(account.accountLogout("u1")).rejects.toThrow();
    const commands = mocks.invoke.mock.calls.map(([command]) => command);
    expect(commands).toContain("auth_session_forget");
  });

  it("signs out on the server, then forgets", async () => {
    serve({ "POST /logout": () => json({ status: "ok" }) });
    const account = await import("./use_account_store");
    await account.accountLogout("u1");
    expect(paths()).toContain("/logout");
    expect(mocks.invoke.mock.calls.some(([command]) => command === "auth_session_forget")).toBe(
      true,
    );
  });
});

describe("signing in with Google", () => {
  it("opens Google's page, waits for the browser to come back, then signs in", async () => {
    let polls = 0;
    serve({
      "POST /auth/google": () =>
        json({ url: "https://accounts.example/g", flow_token: "f1", expires_in: 60 }),
      "POST /auth/google/complete": (body) => {
        expect(body.flow_token).toBe("f1");
        polls += 1;
        return polls < 2 ? json({ status: "pending" }) : json({ user_id: "g1", email: "g@x.test" });
      },
    });
    const account = await import("./use_account_store");
    const launch = vi.fn(async () => undefined);
    const user = await account.accountGoogleSignIn(launch, new AbortController().signal);
    expect(launch).toHaveBeenCalledWith("https://accounts.example/g");
    expect(user).toMatchObject({ id: "g1" });
  });

  it("asks for the code shown in the browser when Google wants it confirmed", async () => {
    const { deliverGoogleSignInCode } =
      await import("@/features/account/google/google_sign_in_code");
    let polls = 0;
    serve({
      "POST /auth/google": () => json({ url: "https://g", flow_token: "f2", expires_in: 60 }),
      "POST /auth/google/complete": (body) => {
        polls += 1;
        if (body.completion_code) return json({ reauthentication_token: "re-1" });
        return json({ status: "confirm" });
      },
    });
    const account = await import("./use_account_store");
    const onAwaitingCode = vi.fn(() => deliverGoogleSignInCode("abcde-fghjk"));
    await expect(
      account.accountGoogleReauthenticate(
        async () => undefined,
        new AbortController().signal,
        onAwaitingCode,
      ),
    ).resolves.toBe("re-1");
    expect(onAwaitingCode).toHaveBeenCalledOnce();
    expect(polls).toBeGreaterThanOrEqual(2);
  });

  it("refuses an answer of the wrong kind", async () => {
    serve({
      "POST /auth/google": () => json({ url: "https://g", flow_token: "f3", expires_in: 60 }),
      "POST /auth/google/complete": () => json({ reauthentication_token: "x" }),
    });
    const account = await import("./use_account_store");
    await expect(
      account.accountGoogleSignIn(async () => undefined, new AbortController().signal),
    ).rejects.toThrow("Unexpected Google sign-in response.");
  });

  it("stops when the person cancels", async () => {
    serve({
      "POST /auth/google": () => json({ url: "https://g", flow_token: "f4", expires_in: 60 }),
    });
    const account = await import("./use_account_store");
    const controller = new AbortController();
    controller.abort(new Error("Canceled"));
    await expect(
      account.accountGoogleSignIn(async () => undefined, controller.signal),
    ).rejects.toThrow();
  });
});

describe("reading the account", () => {
  it("says the sign-in answer was missing a user", async () => {
    serve({ "POST /login": () => json({ username: "ghost" }) });
    const account = await import("./use_account_store");
    await expect(account.accountSignIn("a@x.test", "p")).rejects.toThrow(
      "Sign-in response did not include a user id.",
    );
  });

  it("shows the server's own words when it refuses", async () => {
    serve({ "POST /login": () => json({ error: "Too many attempts, wait a minute" }, 429) });
    const account = await import("./use_account_store");
    await expect(account.accountSignIn("a@x.test", "p")).rejects.toMatchObject({
      status: 429,
      message: expect.stringContaining("Too many attempts"),
    });
  });
});
