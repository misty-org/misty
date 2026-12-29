import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { MemoryRouter, Route, Routes, useLocation } from "react-router-dom";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({ choose: vi.fn(), state: vi.fn(), forget: vi.fn() }));
vi.mock("@/features/account", async () => ({
  ...(await vi.importActual<object>("@/features/account/setup/server_address")),
  OwnerCodeForm: ({ codeHint }: { codeHint: string }) => <p>{codeHint}</p>,
  useAuth: () => ({ user: null, logout: vi.fn() }),
  useFinishSignIn: () => vi.fn(),
}));
vi.mock("@/api/deployment/server_choice", () => ({
  chooseServer: mocks.choose,
  currentAPIBase: () => "",
  isMistyCloud: () => true,
  useServerChoice: (read: (state: { choice: unknown }) => unknown) =>
    read({ choice: { mode: "server", url: "https://api.example.com/v1" } }),
}));
vi.mock("./ServerSetup", () => ({ ServerSetup: () => <p>The checklist</p> }));
vi.mock("./server_wizard", () => ({
  serverWizard: { state: mocks.state, forget: mocks.forget },
}));

import { ServerSetupPage } from "./ServerSetupPage";
import { useServerWizardStore } from "./use_server_wizard_store";

const Where = () => <p data-testid="where">{useLocation().pathname}</p>;
const show = (state?: object) =>
  render(
    <MemoryRouter initialEntries={[{ pathname: "/server-setup", state }]}>
      <Routes>
        <Route path="/server-setup" element={<ServerSetupPage />} />
        <Route path="*" element={<Where />} />
      </Routes>
    </MemoryRouter>,
  );
const press = (name: RegExp | string) => fireEvent.click(screen.getByRole("button", { name }));
const answers = (body: unknown, status = 200) =>
  vi.stubGlobal(
    "fetch",
    vi.fn(async () => new Response(JSON.stringify(body), { status })),
  );

beforeEach(() => {
  mocks.choose.mockReset().mockResolvedValue(undefined);
  mocks.state.mockReset().mockResolvedValue({ saved: [] });
  useServerWizardStore.setState({ info: null, error: "" });
});
afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
});

const typeAddress = async (value: string) => {
  press(/A server that already runs/);
  fireEvent.change(screen.getByLabelText("Address"), { target: { value } });
  press("Continue");
};

it("offers Misty's own server first", async () => {
  show();
  const rows = screen.getAllByRole("listitem").map((row) => row.textContent);
  expect(rows[0]).toContain("Misty’s server");
  press(/Misty’s server/);
  await waitFor(() => expect(screen.getByTestId("where").textContent).toBe("/welcome"));
  expect(mocks.choose).toHaveBeenCalledWith(null);
});

it("moves to a server that already runs, then signs in", async () => {
  answers({ google_sign_in: false, has_owner: true });
  show();
  await typeAddress("misty.example.com");
  await waitFor(() => expect(screen.getByTestId("where").textContent).toBe("/signin"));
  expect(mocks.choose).toHaveBeenCalledWith("https://misty.example.com/v1");
});

it("asks for the owner code when nobody owns the server yet", async () => {
  answers({ google_sign_in: false, has_owner: false });
  show();
  await typeAddress("misty.example.com");
  expect(await screen.findByText("Is this server yours?")).toBeTruthy();
  expect(screen.getByText(/misty-server owner-code/)).toBeTruthy();
  expect(mocks.choose).not.toHaveBeenCalled();
});

it("stays where it is when no Misty server answers", async () => {
  answers("not found", 404);
  show();
  await typeAddress("example.com");
  expect(await screen.findByText(/isn’t a Misty server/)).toBeTruthy();
  expect(mocks.choose).not.toHaveBeenCalled();
});

it("goes on with a setup that was left", async () => {
  mocks.state.mockResolvedValue({
    saved: [{ address: "a", hostname: "misty.example.com", step: "calls", done: ["install"] }],
  });
  show();
  expect(await screen.findByText("Go on with misty.example.com")).toBeTruthy();
  expect(screen.getByText("Step 6 of 8")).toBeTruthy();
  press(/^Go on with/);
  expect(screen.getByText("The checklist")).toBeTruthy();
});
