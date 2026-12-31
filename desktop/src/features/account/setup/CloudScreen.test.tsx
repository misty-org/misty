import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({
  redeemOn: vi.fn(),
  redeem: vi.fn(),
  finish: vi.fn(),
}));
vi.mock("@/features/account/api/api", () => ({ accountAPI: { redeemSetupKeyOn: mocks.redeemOn } }));
vi.mock("@/features/account/sessions/useAccountStore", () => ({
  accountRedeemSetupKey: mocks.redeem,
  accountFinishSetupKey: mocks.finish,
}));

import { useServerChoice } from "@/api/deployment/serverChoice";
import { NoticeViewport } from "@misty-ui/desktop";
import { CloudScreen } from "./CloudScreen";
import { useSetupLinkStore } from "./setupLinkStore";

const key = "misty_setup_ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";

async function submit(address: string) {
  const onRedeemed = vi.fn();
  render(
    <>
      <NoticeViewport />
      <CloudScreen onRedeemed={onRedeemed} onBusy={vi.fn()} />
    </>,
  );
  fireEvent.change(screen.getByLabelText("Sign-in link"), { target: { value: address } });
  fireEvent.change(screen.getByLabelText("Setup key"), { target: { value: key } });
  await act(async () => fireEvent.click(screen.getByRole("button", { name: "Continue" })));
  return onRedeemed;
}

beforeEach(() => {
  vi.resetAllMocks();
  mocks.finish.mockResolvedValue({ id: "account-a" });
  mocks.redeem.mockResolvedValue({ id: "account-a" });
  useSetupLinkStore.setState({ link: null });
  useServerChoice.setState({
    loaded: true,
    choice: { mode: "server", url: "https://current.misty.example/v1" },
  });
});
afterEach(cleanup);

it("never redeems a key on a server this device doesn't use", async () => {
  await submit("other.misty.example");
  expect(mocks.redeemOn).not.toHaveBeenCalled();
});

it("redeems in place on the server this device already uses", async () => {
  const onRedeemed = await submit("current.misty.example");
  expect(mocks.redeemOn).not.toHaveBeenCalled();
  expect(mocks.redeem).toHaveBeenCalledWith(key);
  expect(onRedeemed).toHaveBeenCalled();
});
