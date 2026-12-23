import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { CallPersonMenu } from "./CallPersonMenu";
import type { CallControls, CallPerson } from "@misty/work/calls/call_types";

const person = (extra: Partial<CallPerson> = {}): CallPerson => ({
  id: "ana",
  name: "Ana",
  self: false,
  speaking: false,
  micOn: true,
  sharing: false,
  watching: false,
  weak: false,
  hand: false,
  deafened: false,
  volume: 1,
  audio: [],
  ...extra,
});

const controls = () =>
  ({ setVolume: vi.fn(), lowerHandOf: vi.fn(), moderate: vi.fn() }) as unknown as CallControls;

function open(props: Partial<Parameters<typeof CallPersonMenu>[0]> = {}) {
  const calls = controls();
  const onFocus = vi.fn();
  render(
    <CallPersonMenu
      person={person()}
      controls={calls}
      focused={false}
      onFocus={onFocus}
      moderator={false}
      {...props}
      {...(props.controls ? {} : { controls: calls })}
    />,
  );
  fireEvent.keyDown(screen.getByRole("button", { name: "More", hidden: true }), { key: "Enter" });
  return { calls, onFocus };
}

afterEach(cleanup);

it("focuses on someone and sets how loud they are for you", () => {
  const first = open();
  fireEvent.click(screen.getByRole("menuitemradio", { name: "Volume 50%" }));
  expect(first.calls.setVolume).toHaveBeenCalledWith("ana", 0.5);
  cleanup();
  const second = open();
  fireEvent.click(screen.getByRole("menuitemcheckbox", { name: "Mute for me" }));
  expect(second.calls.setVolume).toHaveBeenCalledWith("ana", 0);
  cleanup();
  const third = open();
  expect(screen.queryByRole("menuitem", { name: "Remove from call" })).toBeNull();
  fireEvent.click(screen.getByRole("menuitem", { name: "Focus" }));
  expect(third.onFocus).toHaveBeenCalled();
});

it("unmutes for you someone you had silenced", () => {
  const { calls } = open({ person: person({ volume: 0 }) });
  const muted = screen.getByRole("menuitemcheckbox", { name: "Mute for me" });
  expect(muted.getAttribute("aria-checked")).toBe("true");
  fireEvent.click(muted);
  expect(calls.setVolume).toHaveBeenCalledWith("ana", 1);
});

it("offers only focus on your own tile", () => {
  open({ person: person({ self: true }), focused: true });
  expect(screen.getByRole("menuitem", { name: "Show everyone" })).toBeTruthy();
  expect(screen.queryByRole("menuitemcheckbox", { name: "Mute for me" })).toBeNull();
});

it("lets a moderator lower a hand, mute and remove someone", () => {
  const moderated = { person: person({ hand: true }), moderator: true };
  const first = open(moderated);
  fireEvent.click(screen.getByRole("menuitem", { name: "Lower their hand" }));
  expect(first.calls.lowerHandOf).toHaveBeenCalledWith("ana");
  cleanup();
  const second = open(moderated);
  fireEvent.click(screen.getByRole("menuitem", { name: "Mute for everyone" }));
  expect(second.calls.moderate).toHaveBeenCalledWith("ana", "mute");
  cleanup();
  const third = open(moderated);
  fireEvent.click(screen.getByRole("menuitem", { name: "Remove from call" }));
  expect(third.calls.moderate).toHaveBeenCalledWith("ana", "remove");
});

it("doesn't offer to mute someone already muted", () => {
  open({ person: person({ micOn: false }), moderator: true });
  expect(screen.queryByRole("menuitem", { name: "Mute for everyone" })).toBeNull();
  expect(screen.queryByRole("menuitem", { name: "Lower their hand" })).toBeNull();
});
