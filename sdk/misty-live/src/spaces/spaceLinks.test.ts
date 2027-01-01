import { expect, it } from "vitest";
import { readMistyLink } from "@misty/core/links/mistyLink";
import { chatLink, libraryLink } from "./spaceLinks";

it("makes links to a file and a message that Misty reads back", () => {
  expect(readMistyLink(libraryLink("s1", "f1"))).toEqual({
    kind: "file",
    spaceId: "s1",
    id: "f1",
  });
  expect(readMistyLink(chatLink("s1", { threadId: "m1", messageId: "m2" }))).toEqual({
    kind: "chat",
    spaceId: "s1",
    conversationId: "",
    threadId: "m1",
    messageId: "m2",
  });
});
