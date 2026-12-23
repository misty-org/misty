import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { FormFactorProvider, TooltipProvider } from "@misty/ui";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import {
  openSignInSheet,
  useSignInSheetStore,
} from "@/features/account/sign-in-sheet/sign_in_sheet_store";

vi.mock("@/features/account", async () => {
  const store = await import("@/features/account/sign-in-sheet/sign_in_sheet_store");
  return {
    useSignInSheetStore: store.useSignInSheetStore,
    SignInForm: (props: {
      email: string;
      onEmailChange: (email: string) => void;
      error: string;
      onErrorChange: (error: string) => void;
      onSuccess: () => void;
    }) => (
      <div data-testid="sign-in-form">
        <input
          aria-label="Email"
          value={props.email}
          onChange={(event) => props.onEmailChange(event.target.value)}
        />
        <button type="button" onClick={props.onSuccess}>
          Complete sign in
        </button>
      </div>
    ),
  };
});

const { MobileSignInSheet } = await import("./MobileSignInSheet");

function renderSheet() {
  return render(
    <FormFactorProvider value="touch">
      <TooltipProvider shortcutHints={false}>
        <MobileSignInSheet />
      </TooltipProvider>
    </FormFactorProvider>,
  );
}

beforeEach(() => {
  useSignInSheetStore.getState().close();
  vi.clearAllMocks();
});

afterEach(() => {
  cleanup();
  useSignInSheetStore.getState().close();
});

describe("MobileSignInSheet", () => {
  it("stays closed when reason is null", () => {
    renderSheet();

    expect(screen.queryByRole("dialog")).toBeNull();
    expect(screen.queryByTestId("sign-in-form")).toBeNull();
  });

  it("opens with the prefilled email when openSignInSheet is called and closes cleanly", async () => {
    renderSheet();

    act(() => openSignInSheet("expired", "user@example.com"));

    expect(screen.getByRole("dialog")).toBeTruthy();
    expect(screen.getByRole("heading", { name: "Sign in" })).toBeTruthy();
    expect((screen.getByLabelText("Email") as HTMLInputElement).value).toBe("user@example.com");

    fireEvent.click(screen.getByRole("button", { name: "Complete sign in" }));

    expect(useSignInSheetStore.getState().reason).toBeNull();
    await waitFor(() => {
      expect(screen.queryByRole("dialog")).toBeNull();
    });
  });
});
