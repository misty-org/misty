import { cleanup, render } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";

const { WorkspaceTabIcon } = await import("./WorkspaceTabIcon");

function icon(surfaceId: string, route: string, placeholder = false) {
  const { container } = render(
    <WorkspaceTabIcon view={{ id: "v", surfaceId, route, placeholder } as never} />,
  );
  const mark = container.firstElementChild;
  return {
    kind: mark?.getAttribute("data-icon") ?? (mark?.tagName === "svg" ? "glyph" : mark?.tagName),
    text: container.textContent,
  };
}

afterEach(cleanup);

describe("a tab's icon", () => {
  it("shows Misty's logo for a new tab and nothing when no tab is given", () => {
    expect(icon("agents", "/agents", true).kind).toBe("glyph");
    cleanup();
    expect(icon("other", "/new").kind).toBe("glyph");
    cleanup();
    const empty = render(<WorkspaceTabIcon />);
    expect(empty.container.firstElementChild).toBeNull();
    expect(empty.container.textContent).toBe("");
  });

  it("wears the agents glyph for an agent page", () => {
    expect(icon("agents", "/agents?agent=plain").kind).toBe("glyph");
  });

  it("wears a Space page's glyph", () => {
    for (const route of [
      "/spaces",
      "/spaces/team/voice/v1",
      "/spaces/team/tasks",
      "/spaces/team/artifacts",
      "/spaces/team/social/misty",
    ]) {
      expect(icon("space", route).kind).toBe("glyph");
      cleanup();
    }
  });

  it("wears the browser glyph for the browser page", () => {
    expect(icon("work", "/browser").kind).toBe("glyph");
  });

  it("wears a folder for Files", () => {
    const { container } = render(
      <WorkspaceTabIcon view={{ id: "v", surfaceId: "work", route: "/files" } as never} />,
    );
    expect(container.querySelector(".lucide-folder")).not.toBeNull();
  });

  it("shows nothing for a surface it doesn't know", () => {
    expect(icon("other", "/other").kind).toBeUndefined();
  });
});
