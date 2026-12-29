import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { MemoryRouter, Route, Routes, useLocation } from "react-router-dom";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

vi.mock("@tauri-apps/plugin-opener", () => ({ openUrl: vi.fn() }));

import { useServerChoice } from "@/api/deployment/server_choice";
import { useSignInSheetStore } from "@/features/account";
import { useSetupStore } from "@/features/account/setup/use_setup_store";
import { WelcomePage } from "./WelcomePage";

function Where() {
  return <p data-testid="where">{useLocation().pathname}</p>;
}

function renderAt(state?: object) {
  render(
    <MemoryRouter initialEntries={[{ pathname: "/welcome", state }]}>
      <Routes>
        <Route path="/welcome" element={<WelcomePage />} />
        <Route path="*" element={<Where />} />
      </Routes>
    </MemoryRouter>,
  );
}

beforeEach(() => {
  useSetupStore.setState({ welcomed: false, tabSidePending: false });
  useSignInSheetStore.getState().close();
  useServerChoice.setState({
    loaded: true,
    choice: { mode: "server", url: "https://misty.example.org/v1" },
  });
});
afterEach(cleanup);

it("gets started by creating an account; setup waits for the first sign-in", () => {
  renderAt();
  fireEvent.click(screen.getByRole("button", { name: "Get started" }));
  expect(useSignInSheetStore.getState().reason).toBeNull();
  expect(screen.getByTestId("where").textContent).toBe("/register");
  expect(useSetupStore.getState().welcomed).toBe(false);
});

it("offers Sign in beside Get started", () => {
  renderAt();
  fireEvent.click(screen.getByRole("button", { name: "Sign in" }));
  expect(screen.getByTestId("where").textContent).toBe("/signin");
});

it.each([null, { mode: "none" as const }])(
  "goes to the sign-in page, not the wizard, with no server chosen: %j",
  (choice) => {
    useServerChoice.setState({ loaded: true, choice });
    renderAt();
    expect(useSignInSheetStore.getState().reason).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Sign in" }));
    expect(useSignInSheetStore.getState().reason).toBeNull();
    expect(screen.getByTestId("where").textContent).toBe("/signin");
  },
);

it("offers a server of your own after Misty’s", () => {
  renderAt();
  fireEvent.click(screen.getByRole("button", { name: "Use my own server" }));
  expect(screen.getByTestId("where").textContent).toBe("/server-setup");
});

it("keeps Sign in and Create account when adding an account", () => {
  renderAt({ addingAccount: true });
  expect(screen.queryByRole("button", { name: "Use my own server" })).toBeNull();
  expect(screen.queryByRole("button", { name: "Get started" })).toBeNull();
  expect(screen.getByRole("button", { name: "Create account" })).toBeTruthy();
});

it("goes back to the page that asked when adding an account", () => {
  renderAt({ addingAccount: true, from: "/spaces/main" });
  fireEvent.click(screen.getByRole("button", { name: "Back" }));
  expect(screen.getByTestId("where").textContent).toBe("/spaces/main");
});

it("greets with the tagline and links the terms in sentence case", () => {
  renderAt();
  expect(screen.getByText("Build together with AI.")).toBeTruthy();
  expect(screen.getByRole("button", { name: "Privacy policy" })).toBeTruthy();
});
