import { renderHook } from "@testing-library/react";
import { expect, it } from "vitest";
import { featured, STRIP_SEEN, useStableOrder } from "@misty/work/calls/call_stage_order";
import type { CallPerson, CallVideo } from "@misty/work/calls/call_types";

const video = (name: string): CallVideo =>
  ({ name, attach: () => undefined, detach: () => undefined }) as unknown as CallVideo;

const person = (id: string, extra: Partial<CallPerson> = {}): CallPerson => ({
  id,
  name: id,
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

it("features the pinned person's screen before their camera", () => {
  const screen = video("ana screen");
  const camera = video("ana camera");
  const people = [
    person("me", { self: true, camera: video("me") }),
    person("ana", { screen, camera }),
  ];
  expect(featured(people, "ana")).toBe(screen);
  expect(featured([person("ana", { camera })], "ana")).toBe(camera);
});

it("without a pin, features someone else's screen, then their camera, then your own", () => {
  const mine = video("mine");
  const benCam = video("ben cam");
  const anaScreen = video("ana screen");
  const me = person("me", { self: true, camera: mine, screen: video("my screen") });
  expect(
    featured([me, person("ben", { camera: benCam }), person("ana", { screen: anaScreen })], null),
  ).toBe(anaScreen);
  expect(featured([me, person("ben", { camera: benCam })], null)).toBe(benCam);
  expect(featured([me, person("ben")], null)).toBe(mine);
  expect(featured([person("ben")], null)).toBeUndefined();
});

it("keeps yourself first and holds everyone's place as people come and go", () => {
  const { result, rerender } = renderHook(({ people }) => useStableOrder(people, false), {
    initialProps: { people: [person("ana"), person("me", { self: true }), person("ben")] },
  });
  expect(result.current.map((p) => p.id)).toEqual(["me", "ana", "ben"]);
  rerender({ people: [person("ben"), person("cy"), person("me", { self: true }), person("ana")] });
  expect(result.current.map((p) => p.id)).toEqual(["me", "ana", "ben", "cy"]);
  rerender({ people: [person("cy"), person("me", { self: true })] });
  expect(result.current.map((p) => p.id)).toEqual(["me", "cy"]);
});

it("in focus, brings someone who starts speaking out of the hidden part of the strip", () => {
  const ids = ["me", "a", "b", "c", "d", "e"];
  const make = (speaking?: string) =>
    ids.map((id) => person(id, { self: id === "me", speaking: id === speaking }));
  const { result, rerender } = renderHook(({ people }) => useStableOrder(people, true), {
    initialProps: { people: make() },
  });
  expect(result.current.map((p) => p.id)).toEqual(ids);
  rerender({ people: make("e") });
  const order = result.current.map((p) => p.id);
  expect(order[0]).toBe("me");
  expect(order.indexOf("e")).toBeLessThan(STRIP_SEEN);
});

it("leaves the order alone outside focus when someone speaks", () => {
  const ids = ["me", "a", "b", "c", "d"];
  const make = (speaking?: string) =>
    ids.map((id) => person(id, { self: id === "me", speaking: id === speaking }));
  const { result, rerender } = renderHook(({ people }) => useStableOrder(people, false), {
    initialProps: { people: make() },
  });
  rerender({ people: make("d") });
  expect(result.current.map((p) => p.id)).toEqual(ids);
});
