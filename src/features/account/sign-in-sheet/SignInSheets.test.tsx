import "@/setup/feature_seams_desktop";
import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import type { ReactNode } from "react";
import { MemoryRouter, useLocation } from "react-router-dom";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({
  suspend: vi.fn(),
  logout: vi.fn().mockResolvedValue(undefined),
}));
vi.mock("@/features/app-windows/page-runtime/browser_overlay_runtime", async (importOriginal) => ({
  ...(await importOriginal<Record<string, unknown>>()),
  setBrowserWebviewsSuspended: mocks.suspend,
}));
vi.mock("@/features/account/AuthContext", () => ({ useAuth: () => ({ logout: mocks.logout }) }));
vi.mock("@/features/account/components/SignInForm", () => ({
  default: () => <form aria-label="Sign in form" />,
}));
vi.mock("@/features/account/components/RegisterForm", () => ({
  default: () => <form aria-label="Create account form" />,
}));
vi.mock("@tauri-apps/plugin-opener", () => ({ openUrl: vi.fn() }));
import { useServerChoice } from "@/api/deployment/server_choice";
import { SignInSheet as Sheet } from "./SignInSheet";
import { openSignInSheet, useSignInSheetStore } from "./sign_in_sheet_store";
import { openSignOutSheet, SignOutSheet } from "./SignOutSheet";

let where: ReturnType<typeof useLocation>;
function Where(): ReactNode {
  where = useLocation();
  return null;
}

function SignInSheet(): ReactNode {
  return (
    <MemoryRouter initialEntries={["/browser/page"]}>
      <Sheet />
      <Where />
    </MemoryRouter>
  );
}

beforeEach(() => {
  useSignInSheetStore.getState().close();
  useServerChoice.setState({ loaded: true, choice: null });
  vi.clearAllMocks();
});
afterEach(cleanup);

it.each(["sync", "space", "invite", "agents"] as const)(
  "goes to the welcome pages when an account is asked for: %s",
  (reason) => {
    render(<SignInSheet />);
    act(() => openSignInSheet(reason));
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(useSignInSheetStore.getState().reason).toBeNull();
    expect(where.pathname).toBe("/welcome");
    expect(where.state).toEqual({ from: "/browser/page", addingAccount: true });
  },
);

it("goes straight to sign-in from a Sign in button", () => {
  render(<SignInSheet />);
  act(() => openSignInSheet("account"));
  expect(where.pathname).toBe("/signin");
  expect(where.state).toEqual({ from: "/browser/page", addingAccount: true });
});

it("goes straight to sign-in for an expired session, with its email", () => {
  render(<SignInSheet />);
  act(() => openSignInSheet("expired", "person@example.com"));
  expect(screen.queryByRole("dialog")).toBeNull();
  expect(where.pathname).toBe("/signin");
  expect(where.state).toEqual({
    from: "/browser/page",
    addingAccount: true,
    reauthenticateEmail: "person@example.com",
  });
});

it("goes back to the page with Not now, hiding page views only while open", () => {
  render(<SignInSheet />);
  act(() => openSignInSheet("setup"));
  expect(mocks.suspend).toHaveBeenLastCalledWith(true, "sign-in-sheet");
  fireEvent.click(screen.getByRole("button", { name: "Not now" }));
  expect(screen.queryByRole("dialog")).toBeNull();
  expect(useSignInSheetStore.getState().reason).toBeNull();
  expect(mocks.suspend).toHaveBeenLastCalledWith(false, "sign-in-sheet");
});

it("signs out keeping browsing data unless removing it is chosen", async () => {
  render(<SignOutSheet />);
  act(() => openSignOutSheet());
  expect(screen.getByRole("dialog", { name: "Sign out of Misty?" })).toBeTruthy();
  expect(screen.getByRole("checkbox").getAttribute("aria-checked")).toBe("false");
  await act(async () => fireEvent.click(screen.getByRole("button", { name: "Sign out" })));
  expect(mocks.logout).toHaveBeenLastCalledWith({ removeData: false });

  act(() => openSignOutSheet());
  fireEvent.click(screen.getByRole("checkbox"));
  await act(async () => fireEvent.click(screen.getByRole("button", { name: "Sign out" })));
  expect(mocks.logout).toHaveBeenLastCalledWith({ removeData: true });
});
