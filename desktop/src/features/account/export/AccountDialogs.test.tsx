import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { APIRequestError } from "@api/client/errors";
import type * as UiModule from "@misty-ui/desktop";

const mocks = vi.hoisted(() => ({
  apiRequest: vi.fn(),
  notices: [] as string[],
  google: undefined as
    | undefined
    | { reauthenticate: (token: string) => Promise<void>; disabled?: boolean },
}));

vi.mock("@api/client/request", () => ({ apiRequest: mocks.apiRequest }));
vi.mock("@misty-ui/desktop", async (original) => ({
  ...(await original<typeof UiModule>()),
  useNotice: (show: boolean, options: { message: string }) => {
    if (show) mocks.notices.push(options.message);
  },
}));
vi.mock("@features/account/components/GoogleSignInButton", () => ({
  default: (props: NonNullable<typeof mocks.google>) => {
    mocks.google = props;
    return (
      <button type="button" disabled={props.disabled}>
        Continue with Google
      </button>
    );
  },
}));

import { accountDeletionError, saveAccountExport } from "./accountExport";
import { AccountDeleteDialog } from "./AccountDeleteDialog";
import { AccountExportDialog } from "./AccountExportDialog";

const type = (label: string, value: string) =>
  fireEvent.change(screen.getByLabelText(label), { target: { value } });
const flush = () => act(() => new Promise((resolve) => setTimeout(resolve, 0)));

beforeEach(() => {
  mocks.apiRequest.mockReset();
  mocks.notices = [];
  mocks.google = undefined;
  URL.createObjectURL = vi.fn(() => "blob:export");
  URL.revokeObjectURL = vi.fn();
});
afterEach(cleanup);

describe("deleting the account", () => {
  function open(google = false) {
    const onOpenChange = vi.fn();
    const onDeleted = vi.fn();
    render(
      <AccountDeleteDialog
        open
        onOpenChange={onOpenChange}
        email="ana@misty.test"
        google={google}
        onDeleted={onDeleted}
      />,
    );
    return { onOpenChange, onDeleted };
  }

  it("asks for DELETE and the password before it deletes, then signs out", async () => {
    const { onOpenChange, onDeleted } = open();
    const remove = screen.getByRole("button", { name: "Delete" }) as HTMLButtonElement;
    expect(remove.disabled).toBe(true);
    type("Type DELETE to confirm", "DELETE");
    expect(remove.disabled).toBe(true);
    type("Misty password", "secret");
    expect(remove.disabled).toBe(false);
    mocks.apiRequest.mockResolvedValueOnce({});
    fireEvent.click(remove);
    await flush();
    expect(mocks.apiRequest).toHaveBeenCalledWith("/me/deletion", {
      method: "POST",
      body: JSON.stringify({ password: "secret", confirmation: "DELETE" }),
    });
    expect(onOpenChange).toHaveBeenCalledWith(false);
    expect(onDeleted).toHaveBeenCalled();
  });

  it("says why the server refused and keeps the dialog open", async () => {
    const { onDeleted } = open();
    type("Type DELETE to confirm", "DELETE");
    type("Misty password", "wrong");
    mocks.apiRequest.mockRejectedValueOnce(
      new APIRequestError("x", 401, "account_reauthentication_failed"),
    );
    fireEvent.click(screen.getByRole("button", { name: "Delete" }));
    await flush();
    expect(mocks.notices).toContain("That password didn't work. Try again.");
    expect(onDeleted).not.toHaveBeenCalled();
  });

  it("proves a Google account through Google once DELETE is typed", async () => {
    const { onDeleted } = open(true);
    expect(screen.queryByLabelText("Misty password")).toBeNull();
    expect(mocks.google!.disabled).toBe(true);
    type("Type DELETE to confirm", "DELETE");
    expect(mocks.google!.disabled).toBe(false);
    mocks.apiRequest.mockResolvedValueOnce({});
    await act(() => mocks.google!.reauthenticate("google-proof"));
    expect(JSON.parse(mocks.apiRequest.mock.calls[0]![1].body)).toEqual({
      reauthentication_token: "google-proof",
      confirmation: "DELETE",
    });
    expect(onDeleted).toHaveBeenCalled();
  });

  it("names the Spaces still owned, or explains another refusal", () => {
    const owned = new APIRequestError(
      "x",
      409,
      "account_deletion_space_ownership",
      JSON.stringify({ spaces: [{ name: "Harbor" }, { name: "Atlas" }] }),
    );
    expect(accountDeletionError(owned)).toBe(
      "Hand over or delete the Spaces you own first: Harbor, Atlas.",
    );
    expect(
      accountDeletionError(new APIRequestError("x", 409, "account_deletion_space_ownership", "?")),
    ).toBe("Hand over or delete the Spaces you own first.");
    expect(
      accountDeletionError(new APIRequestError("x", 409, "account_deletion_already_pending")),
    ).toBe("This account is already being deleted.");
    expect(accountDeletionError(new Error("x"))).toBe(
      "The account couldn't be deleted. Try again.",
    );
  });
});

describe("exporting the account", () => {
  it("saves the export to downloads and says where", async () => {
    const click = vi.spyOn(HTMLAnchorElement.prototype, "click").mockImplementation(() => {});
    render(<AccountExportDialog open onOpenChange={vi.fn()} email="a@b.c" google={false} />);
    const exportButton = screen.getByRole("button", { name: "Export" }) as HTMLButtonElement;
    expect(exportButton.disabled).toBe(true);
    type("Misty password", "pw");
    mocks.apiRequest.mockResolvedValueOnce({ account: { id: "u1" } });
    fireEvent.click(exportButton);
    await flush();
    expect(click).toHaveBeenCalled();
    expect(screen.getByRole("status").textContent).toMatch(
      /^Saved misty-account-\d{4}-\d{2}-\d{2}\.json to your downloads\.$/,
    );
    expect(screen.getByRole("button", { name: "Done" })).toBeTruthy();
  });

  it("says when the password is wrong", async () => {
    render(<AccountExportDialog open onOpenChange={vi.fn()} email="a@b.c" google={false} />);
    type("Misty password", "pw");
    mocks.apiRequest.mockRejectedValueOnce(
      new APIRequestError("x", 401, "account_reauthentication_failed"),
    );
    fireEvent.click(screen.getByRole("button", { name: "Export" }));
    await flush();
    expect(mocks.notices).toContain("That password didn't work. Try again.");
    expect(screen.queryByRole("status")).toBeNull();
  });

  it("exports a Google account through Google", async () => {
    vi.spyOn(HTMLAnchorElement.prototype, "click").mockImplementation(() => {});
    render(<AccountExportDialog open onOpenChange={vi.fn()} email="a@b.c" google />);
    mocks.apiRequest.mockResolvedValueOnce({});
    await act(() => mocks.google!.reauthenticate("proof"));
    expect(JSON.parse(mocks.apiRequest.mock.calls[0]![1].body)).toEqual({
      reauthentication_token: "proof",
    });
  });

  it("names the export file for the day it was made", () => {
    vi.spyOn(HTMLAnchorElement.prototype, "click").mockImplementation(() => {});
    expect(saveAccountExport({}, new Date("2026-03-04T10:00:00Z"))).toBe(
      "misty-account-2026-03-04.json",
    );
    expect(URL.revokeObjectURL).toHaveBeenCalledWith("blob:export");
  });
});
