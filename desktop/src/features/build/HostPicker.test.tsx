import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { HostPickerDialog } from "./HostPicker";

const mocks = vi.hoisted(() => ({ invoke: vi.fn() }));

vi.mock("@api/native/invoke", () => ({ invoke: mocks.invoke }));

beforeEach(() => {
  vi.clearAllMocks();
  mocks.invoke.mockImplementation(async (command: string) => {
    if (command === "host_remotes_status") {
      return [
        {
          name: "This machine",
          target: "local",
          local: true,
          online: true,
          session: "default",
          forward_agent: false,
          terminals: 2,
          running: 1,
          waiting: 0,
          bootstrap_command: "",
        },
        {
          name: "Buildbox",
          target: "dev@buildbox",
          local: false,
          online: true,
          session: "default",
          forward_agent: false,
          terminals: 1,
          running: 0,
          waiting: 0,
          bootstrap_command: "",
        },
      ];
    }
    if (command === "host_remotes_save") return [];
    return true;
  });
});

afterEach(() => cleanup());

describe("HostPickerDialog", () => {
  it("shows the saved servers and takes one off", async () => {
    render(<HostPickerDialog open onClose={vi.fn()} />);
    await waitFor(() => expect(screen.getByText("Buildbox")).toBeTruthy());
    expect(screen.queryByText("This machine")).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Remove Buildbox" }));
    await waitFor(() =>
      expect(mocks.invoke).toHaveBeenCalledWith("host_remotes_remove", { name: "Buildbox" }),
    );
  });

  it("rejects SSH flag injection when adding a host", async () => {
    render(<HostPickerDialog open onClose={vi.fn()} />);
    await waitFor(() => expect(screen.getByText("Buildbox")).toBeTruthy());

    fireEvent.click(screen.getByRole("button", { name: "Add server" }));
    fireEvent.change(screen.getByPlaceholderText("Buildbox"), { target: { value: "Evil" } });
    fireEvent.change(screen.getByPlaceholderText("dev@buildbox.internal"), {
      target: { value: "-oProxyCommand=sh" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Save server" }));

    expect(screen.getByRole("alert").textContent).toContain("Enter an address");
    expect(mocks.invoke).not.toHaveBeenCalledWith("host_remotes_save", expect.anything());
  });
});
