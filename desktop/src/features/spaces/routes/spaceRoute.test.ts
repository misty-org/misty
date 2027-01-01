import { expect, it } from "vitest";
import { roomKinds, roomPath, type RoomKind } from "@features/spaces/rooms/roomKinds";
import { artifactIdFromRoute } from "./spaceRoute";

it("finds the file of every editor's route, a Note's too, so the window bar shows who is in it", () => {
  for (const kind of Object.keys(roomKinds) as RoomKind[])
    expect(artifactIdFromRoute(`${roomPath("one", kind, "a file")}?view=read`), kind).toBe(
      "a file",
    );
});

it("finds no file where none is open", () => {
  for (const route of [undefined, "", "/build", "/spaces/one/page", "/spaces/one/tasks/p1"])
    expect(artifactIdFromRoute(route)).toBeNull();
  expect(artifactIdFromRoute("/spaces/one/page/%E0%A4%A")).toBeNull();
});
