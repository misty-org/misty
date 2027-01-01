import {
  ClipboardPaste,
  Copy,
  Files,
  Keyboard,
  LayoutGrid,
  Lock,
  LockOpen,
  Maximize,
  Pencil,
  Play,
  Plus,
  Power,
  Redo2,
  Scissors,
  Search,
  SquareDashedMousePointer,
  StepForward,
  Trash2,
  Undo2,
} from "lucide-react";
import { ContextMenuContent, MenuItem, MenuSeparator } from "@misty-ui/desktop";
import { isTrigger } from "@misty/agent-kit/workflows";
import { useEditor, useEditorState, useWorkflow } from "./workflowEditor";

/** What a right-click on a block, or on several that are selected, can do. */
function BlockItems({
  id,
  onRename,
  onRemove,
}: {
  id: string;
  onRename(id: string): void;
  onRemove(): void;
}) {
  const editor = useEditor();
  const workflow = useWorkflow();
  const selected = useEditorState((state) => state.selected);
  const run = useEditorState((state) => state.run);
  const block = workflow.blocks[id]!;
  const ids = selected.includes(id) ? selected : [id];
  const several = ids.length > 1;
  const all = (what: "enabled" | "locked") => ids.every((each) => workflow.blocks[each]?.[what]);
  const { locked } = workflow;
  const frozen = useEditorState((state) => state.frozen);
  const runs = !several && !frozen && block.type !== "note";
  return (
    <>
      {runs ? (
        <>
          <MenuItem
            icon={Play}
            label={isTrigger(block.type) ? "Run" : "Run up to here"}
            onSelect={() => void editor.run(isTrigger(block.type) ? { from: id } : { until: id })}
          />
          {isTrigger(block.type) || block.parentId ? null : (
            <MenuItem
              icon={StepForward}
              label="Run from here"
              disabled={!run?.endedAt}
              onSelect={() => void editor.run({ again: id, run: run!.id })}
            />
          )}
          <MenuSeparator />
        </>
      ) : null}
      {several ? null : (
        <MenuItem
          icon={Pencil}
          label="Rename"
          shortcut="F2"
          disabled={locked || block.locked}
          onSelect={() => onRename(id)}
        />
      )}
      <MenuItem
        icon={Power}
        label={all("enabled") ? "Turn off" : "Turn on"}
        shortcut="E"
        disabled={locked}
        onSelect={() => editor.setBlocks(ids, "enabled")}
      />
      <MenuItem
        icon={all("locked") ? LockOpen : Lock}
        label={all("locked") ? "Unlock" : "Lock"}
        shortcut="L"
        disabled={locked}
        onSelect={() => editor.setBlocks(ids, "locked")}
      />
      <MenuSeparator />
      <MenuItem
        icon={Scissors}
        label="Cut"
        shortcut="⌘X"
        disabled={locked}
        onSelect={editor.cutSelected}
      />
      <MenuItem icon={Copy} label="Copy" shortcut="⌘C" onSelect={editor.copySelected} />
      <MenuItem
        icon={Files}
        label="Duplicate"
        shortcut="⌘D"
        disabled={locked}
        onSelect={() => editor.duplicate(ids)}
      />
      <MenuSeparator />
      <MenuItem
        icon={Trash2}
        label="Delete"
        shortcut="⌫"
        danger
        disabled={locked || ids.every((each) => workflow.blocks[each]?.locked)}
        onSelect={onRemove}
      />
    </>
  );
}

/** The canvas's right-click menu: a block's own, or the workflow's. */
export function CanvasMenu({
  target,
  onRename,
  onRemove,
  onAdd,
  onFind,
  onTidy,
  onFit,
  onShortcuts,
}: {
  /** The block that was clicked, or nothing. */
  target: string;
  onRename(id: string): void;
  onRemove(): void;
  onAdd(): void;
  onFind(): void;
  onTidy(): void;
  onFit(): void;
  onShortcuts(): void;
}) {
  const editor = useEditor();
  const workflow = useWorkflow();
  const { locked } = workflow;
  const undo = useEditorState((state) => state.past.length > 0);
  const redo = useEditorState((state) => state.future.length > 0);
  return (
    <ContextMenuContent>
      {workflow.blocks[target] ? (
        <BlockItems id={target} onRename={onRename} onRemove={onRemove} />
      ) : (
        <>
          <MenuItem
            icon={Plus}
            label="Add a block"
            shortcut="A"
            disabled={locked}
            onSelect={onAdd}
          />
          <MenuItem
            icon={ClipboardPaste}
            label="Paste"
            shortcut="⌘V"
            disabled={locked}
            onSelect={editor.paste}
          />
          <MenuItem
            icon={SquareDashedMousePointer}
            label="Select all"
            shortcut="⌘A"
            onSelect={() => editor.select(Object.keys(workflow.blocks))}
          />
          <MenuSeparator />
          <MenuItem
            icon={Undo2}
            label="Undo"
            shortcut="⌘Z"
            disabled={!undo}
            onSelect={editor.undo}
          />
          <MenuItem
            icon={Redo2}
            label="Redo"
            shortcut="⇧⌘Z"
            disabled={!redo}
            onSelect={editor.redo}
          />
          <MenuSeparator />
          <MenuItem icon={Search} label="Find and replace" shortcut="⌘F" onSelect={onFind} />
          <MenuItem
            icon={LayoutGrid}
            label="Tidy up"
            shortcut="⇧L"
            disabled={locked}
            onSelect={onTidy}
          />
          <MenuItem icon={Maximize} label="Show everything" shortcut="⇧1" onSelect={onFit} />
          <MenuItem
            icon={Keyboard}
            label="Keyboard shortcuts"
            shortcut="?"
            onSelect={onShortcuts}
          />
        </>
      )}
    </ContextMenuContent>
  );
}
