import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { FormFactorProvider, TooltipProvider } from "@misty/ui";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { mistyCloudServer, useServerChoice } from "@/api/deployment/server_choice";
import { MobileAuthFlow } from "./MobileAuthFlow";

const mocks = vi.hoisted(() => ({
  authenticateAccount: vi.fn(),
  accountRegister: vi.fn(),
  accountSignIn: vi.fn(),
  accountCompleteDeviceSignIn: vi.fn(),
  accountWaitForConfirmation: vi.fn(),
  deviceStart: vi.fn(),
  deviceWait: vi.fn(),
}));

vi.mock("@/features/account", () => ({
  useAuth: () => ({
    user: null,
    transitioning: false,
    authenticateAccount: mocks.authenticateAccount,
  }),
  SignInForm: (props: {
    email: string;
    onEmailChange: (email: string) => void;
    error: string;
    onErrorChange: (error: string) => void;
    onSuccess: () => void;
  }) => (
    <div data-testid="sign-in-form">
      <input
        aria-label="Sign in email"
        value={props.email}
        onChange={(event) => props.onEmailChange(event.target.value)}
      />
      <button type="button" onClick={props.onSuccess}>
        Mock sign in
      </button>
    </div>
  ),
  ServerSection: () => <div data-testid="server-section">Server details</div>,
  accountRegister: mocks.accountRegister,
  accountSignIn: mocks.accountSignIn,
  accountCompleteDeviceSignIn: mocks.accountCompleteDeviceSignIn,
  accountWaitForConfirmation: mocks.accountWaitForConfirmation,
  deviceSignInAPI: {
    start: mocks.deviceStart,
    wait: mocks.deviceWait,
  },
}));

function renderAuthFlow(onSuccess?: () => void) {
  return render(
    <FormFactorProvider value="touch">
      <TooltipProvider shortcutHints={false}>
        <MobileAuthFlow onSuccess={onSuccess} />
      </TooltipProvider>
    </FormFactorProvider>,
  );
}

describe("MobileAuthFlow", () => {
  afterEach(() => {
    cleanup();
  });

  beforeEach(() => {
    vi.clearAllMocks();
    useServerChoice.setState({
      loaded: true,
      choice: { mode: "server", url: mistyCloudServer() },
    });
    mocks.authenticateAccount.mockImplementation(async (run: () => Promise<unknown>) => run());
    mocks.accountRegister.mockResolvedValue({
      id: "user-1",
      username: "alex",
      email: "alex@example.com",
      provider: "password",
    });
    mocks.accountSignIn.mockResolvedValue({
      id: "user-1",
      username: "alex",
      email: "alex@example.com",
      provider: "password",
    });
    mocks.accountCompleteDeviceSignIn.mockResolvedValue({
      id: "user-1",
      username: "alex",
      email: "alex@example.com",
      provider: "misty",
    });
    mocks.deviceStart.mockResolvedValue({
      id: "dsi_mobile_1",
      user_code: "BCDF-GHJK",
      verification_url: "misty://device?code=BCDF-GHJK",
      expires_in: 600,
    });
    mocks.deviceWait.mockReturnValue(new Promise(() => undefined));
    mocks.accountWaitForConfirmation.mockReturnValue(new Promise(() => undefined));
  });

  it("renders Sign in screen with SignInForm, Create an account link, and Server row", () => {
    renderAuthFlow();

    expect(screen.getByRole("heading", { name: "Sign in" })).toBeTruthy();
    expect(screen.getByTestId("sign-in-form")).toBeTruthy();
    expect(screen.getByText("Create an account")).toBeTruthy();
    expect(screen.getByText("Misty Cloud")).toBeTruthy();
  });

  it("pushes Register screen and creates an account", async () => {
    const onSuccess = vi.fn();
    renderAuthFlow(onSuccess);

    fireEvent.click(screen.getByText("Create an account"));

    expect(screen.getByRole("heading", { name: "Create an account" })).toBeTruthy();
    fireEvent.change(screen.getByLabelText("Username"), { target: { value: "alex_m" } });
    fireEvent.change(screen.getByLabelText("Email"), { target: { value: "alex@example.com" } });
    fireEvent.change(screen.getByLabelText("Password"), { target: { value: "CorrectHorse1!" } });
    fireEvent.click(screen.getByRole("button", { name: "Create account" }));

    await waitFor(() => {
      expect(mocks.accountRegister).toHaveBeenCalledWith(
        "alex_m",
        "alex@example.com",
        "CorrectHorse1!",
      );
      expect(onSuccess).toHaveBeenCalledTimes(1);
    });
  });

  it("shows confirmation state when email verification is required", async () => {
    const confirmError = new Error("Check your email");
    confirmError.name = "ConfirmEmailSent";
    mocks.accountRegister.mockRejectedValueOnce(confirmError);

    renderAuthFlow();
    fireEvent.click(screen.getByText("Create an account"));

    fireEvent.change(screen.getByLabelText("Username"), { target: { value: "alex_m" } });
    fireEvent.change(screen.getByLabelText("Email"), { target: { value: "alex@example.com" } });
    fireEvent.change(screen.getByLabelText("Password"), { target: { value: "CorrectHorse1!" } });
    fireEvent.click(screen.getByRole("button", { name: "Create account" }));

    expect(
      await screen.findByText(
        "We sent a link to alex@example.com. Open it to finish creating your account.",
      ),
    ).toBeTruthy();
  });

  it("pushes Server screen and updates server choice to a custom self-hosted URL", () => {
    renderAuthFlow();

    fireEvent.click(screen.getByRole("button", { name: "Change" }));

    expect(screen.getByRole("heading", { name: "Server" })).toBeTruthy();
    expect(screen.getByTestId("server-section")).toBeTruthy();

    fireEvent.click(screen.getByRole("radio", { name: "Custom server" }));
    fireEvent.change(screen.getByLabelText("Server address"), {
      target: { value: "https://misty.example.com" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Use this server" }));

    expect(useServerChoice.getState().choice).toEqual({
      mode: "server",
      url: "https://misty.example.com/v1",
    });
  });

  it("pairs with desktop via QR code and completes sign-in on approval", async () => {
    const onSuccess = vi.fn();
    mocks.deviceWait.mockResolvedValueOnce({ status: "approved", session_id: "ses_1" });
    renderAuthFlow(onSuccess);

    fireEvent.click(screen.getByRole("button", { name: "Pair with desktop" }));

    await waitFor(() => {
      expect(mocks.deviceStart).toHaveBeenCalledWith({ name: "Misty Mobile", client: "mobile" });
      expect(screen.getByText("BCDF-GHJK")).toBeTruthy();
      expect(mocks.accountCompleteDeviceSignIn).toHaveBeenCalledTimes(1);
      expect(onSuccess).toHaveBeenCalledTimes(1);
    });
  });
});
