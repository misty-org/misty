import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import {
  EditorDockLayout,
  EditorErrorList,
  EditorInlineEditBox,
  EditorKeepUndoBar,
  EditorRebaseList,
  TooltipProvider,
  type EditorDockBlock,
  type EditorRebaseEntry,
} from "@misty/ui";
import {
  EDITOR_LAYOUT_PRESETS,
  blockSideOf,
  createDefaultEditorLayout,
  moveBlockInAreas,
  type EditorBlockId,
} from "@/features/editor";
import { EditorToolbarMenu } from "./EditorToolbarMenu";

vi.mock("@/shared/platform/os", () => ({ browserAvailable: () => false }));
vi.mock("@/shared/lib/open_route", () => ({ requestOpenRoute: vi.fn() }));

afterEach(cleanup);

describe("Editor full IDE experience integration", () => {
  it("renders four-area dock layout with blocks, split code surface, and layout presets", () => {
    const layout = createDefaultEditorLayout();
    const onMoveBlock = vi.fn();
    const onCloseBlock = vi.fn();

    const blocks: Partial<Record<EditorBlockId, EditorDockBlock<EditorBlockId>>> = {
      files: { id: "files", name: "Files", content: <div>File tree ready</div> },
      changes: { id: "changes", name: "Changes", content: <div>Git changes ready</div> },
      terminal: { id: "terminal", name: "Terminal", content: <div>Terminal ready</div> },
      agent: { id: "agent", name: "Agent", content: <div>Agent chat ready</div> },
      problems: {
        id: "problems",
        name: "Problems",
        content: (
          <EditorErrorList
            items={[
              {
                id: "d1",
                path: "src/app.ts",
                line: 14,
                column: 3,
                severity: "error",
                message: "Type 'string' is not assignable to type 'number'.",
                source: "ts",
              },
            ]}
            onSelect={() => undefined}
          />
        ),
      },
    };

    const withProblems = moveBlockInAreas(layout.areas, "problems", "bottom");
    expect(blockSideOf(withProblems, "problems")).toBe("bottom");

    render(
      <TooltipProvider>
        <div className="h-[720px] w-[1280px]">
          <EditorDockLayout<EditorBlockId>
            areas={withProblems}
            blocks={blocks}
            sizes={layout.sizes}
            onSizesChange={() => undefined}
            onMoveBlock={onMoveBlock}
            onCloseBlock={onCloseBlock}
            center={
              <div>
                <EditorToolbarMenu
                  entry={{ id: "ws-1", name: "Misty", folder: "/repo", archived: false }}
                  entries={[{ id: "ws-1", name: "Misty", folder: "/repo", archived: false }]}
                  areas={withProblems}
                  activePreset={null}
                  onToggleBlock={() => undefined}
                  onApplyPreset={() => undefined}
                  onResetLayout={() => undefined}
                />
                <EditorKeepUndoBar
                  label="src/app.ts"
                  count={2}
                  onUndoAll={() => undefined}
                  onKeepAll={() => undefined}
                />
                <EditorInlineEditBox
                  value="Add null guard"
                  onChange={() => undefined}
                  onCancel={() => undefined}
                  onSubmit={() => undefined}
                />
              </div>
            }
          />
        </div>
      </TooltipProvider>,
    );

    expect(screen.getByText("File tree ready")).toBeTruthy();
    expect(screen.getByText("Git changes ready")).toBeTruthy();
    expect(screen.getByText("Terminal ready")).toBeTruthy();
    expect(screen.getByText("Agent chat ready")).toBeTruthy();
    expect(screen.getByText("Type 'string' is not assignable to type 'number'.")).toBeTruthy();
    expect(screen.getByText("Review edits in src/app.ts")).toBeTruthy();
    expect(screen.getByRole("button", { name: "Undo all" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Keep all" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Apply edit" })).toBeTruthy();
    expect(Object.keys(EDITOR_LAYOUT_PRESETS)).toEqual([
      "Editor only",
      "With agent",
      "Review",
      "Git",
      "Everything",
    ]);
  });

  it("reorders rebase plan items interactively", () => {
    const entries: EditorRebaseEntry[] = [
      { sha: "111", shortSha: "111", subject: "first", action: "pick" },
      { sha: "222", shortSha: "222", subject: "second", action: "squash" },
    ];
    const onChange = vi.fn();
    render(
      <TooltipProvider>
        <EditorRebaseList entries={entries} onChange={onChange} />
      </TooltipProvider>,
    );
    fireEvent.click(screen.getByRole("button", { name: "Move 222 up" }));
    expect(onChange).toHaveBeenCalledWith([entries[1], entries[0]]);
  });
});
