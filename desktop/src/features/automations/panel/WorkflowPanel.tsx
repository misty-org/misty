import { useState } from "react";
import {
  Braces,
  Copy,
  Download,
  LayoutGrid,
  Lock,
  LockOpen,
  MessageCircle,
  MoreHorizontal,
  Play,
  SquarePen,
  Square,
  Trash2,
} from "lucide-react";
import {
  Button,
  ChoiceGroup,
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuTrigger,
  FramedBar,
  IconButton,
  MenuItem,
  MenuSeparator,
  RowTools,
  Text,
  useConfirmDelete,
} from "@misty-ui/desktop";
import { inputsOf } from "@misty/agent-kit/workflows";
import { DeployDialog } from "@features/automations/DeployDialog";
import { RunChat } from "@features/automations/RunChat";
import { chatKey, startOver } from "@features/automations/runChatHelpers";
import { RunDialog } from "@features/automations/RunDialog";
import { VariablesDialog } from "@features/automations/VariablesDialog";
import {
  download,
  fileNameOf,
  workflowText,
} from "@features/automations/workflowFiles";
import {
  useEditor,
  useEditorState,
  useWorkflow,
  type PanelTab,
} from "@features/automations/workflowEditor";
import { tidy } from "@features/automations/tidyWorkflow";
import { askHost, attempt } from "@features/automations/workflowHost";
import { useList } from "@features/automations/workflowLists";
import { openPlace } from "@features/automations/workflowPaths";
import { duplicateWorkflow } from "@features/automations/workflowActions";
import { BlockTab } from "./BlockTab";
import { ChatTab } from "./ChatTab";
import { CodeTab } from "./CodeTab";
import { ToolbarTab } from "./ToolbarTab";

const tabs = [
  { value: "chat", label: "Chat" },
  { value: "toolbar", label: "Toolbar" },
  { value: "editor", label: "Editor" },
  { value: "code", label: "Code" },
] as const satisfies readonly { value: PanelTab; label: string }[];

function PanelMenu({ onVariables }: { onVariables(): void }) {
  const editor = useEditor();
  const workflow = useWorkflow();
  const forms = useEditorState((state) => state.forms);
  const { confirm, dialog } = useConfirmDelete();
  // Locking has to work on a workflow that can't be changed, so it is saved on its own.
  const lock = () => {
    const { store } = editor;
    const now = store.getState().workflow!;
    void attempt(async () => {
      await editor.save();
      await askHost("save", { workflow: { ...now, locked: !now.locked } });
      await editor.reload();
    });
  };
  return (
    <>
      <DropdownMenu>
        <DropdownMenuTrigger asChild>
          <IconButton label="Workflow actions">
            <MoreHorizontal />
          </IconButton>
        </DropdownMenuTrigger>
        <DropdownMenuContent align="start">
          <MenuItem
            icon={LayoutGrid}
            label="Tidy up"
            shortcut="⇧L"
            disabled={workflow.locked}
            onSelect={() => editor.change(tidy)}
          />
          <MenuItem icon={Braces} label="Variables" onSelect={onVariables} />
          <MenuItem
            icon={workflow.locked ? LockOpen : Lock}
            label={workflow.locked ? "Unlock workflow" : "Lock workflow"}
            onSelect={lock}
          />
          <MenuSeparator />
          <MenuItem
            icon={Download}
            label="Export workflow"
            onSelect={() =>
              download(fileNameOf(workflow.name, "json"), workflowText(workflow, forms, true))
            }
          />
          <MenuItem
            icon={Copy}
            label="Duplicate"
            onSelect={() => void duplicateWorkflow(workflow.id)}
          />
          <MenuSeparator />
          <MenuItem
            icon={Trash2}
            label="Delete"
            danger
            onSelect={() =>
              void confirm({
                title: "Delete this workflow?",
                what: `${workflow.name}, its versions and its runs are deleted from this computer.`,
                onConfirm: async () => {
                  await attempt(() => askHost("delete", { id: workflow.id }));
                  openPlace({ view: "chat" });
                },
              })
            }
          />
        </DropdownMenuContent>
      </DropdownMenu>
      {dialog}
    </>
  );
}

export function WorkflowPanel() {
  const editor = useEditor();
  const workflow = useWorkflow();
  const tab = useEditorState((state) => state.tab);
  const run = useEditorState((state) => state.run);
  const live = useList("overview").items?.workflows.find(({ id }) => id === workflow.id)?.live;
  const [open, setOpen] = useState<"" | "variables" | "deploy">("");
  const [talking, setTalking] = useState(false);
  const [given, setGiven] = useState<Record<string, unknown>>({});
  const fields = inputsOf(workflow);
  const asking = useEditorState((state) => state.asking);
  const going = Boolean(run && !run.endedAt);
  const start = (input: Record<string, unknown>) => {
    setGiven(input);
    editor.setAsking(false);
    void editor.run({ input });
  };
  return (
    <div className="flex h-full min-h-0 flex-col">
      <FramedBar
        size="tools"
        aria-label="Workflow"
        start={
          <>
            <PanelMenu onVariables={() => setOpen("variables")} />
            <IconButton
              label={talking ? "Back to the editor" : "Talk to it"}
              aria-pressed={talking}
              onClick={() => setTalking(!talking)}
            >
              <MessageCircle />
            </IconButton>
          </>
        }
      >
        <Button size="sm" variant="secondary" onClick={() => setOpen("deploy")}>
          {live ? "Live" : "Deploy"}
        </Button>
        <Button size="sm" variant="primary" icon={going ? Square : Play} onClick={editor.runOrStop}>
          {going ? "Stop" : "Run"}
        </Button>
      </FramedBar>
      {talking ? (
        <>
          <div className="flex items-center justify-between px-3 pt-3">
            <Text size="control">Chat with this draft</Text>
            <RowTools>
              <IconButton label="Start over" onClick={() => startOver(chatKey(workflow.id, false))}>
                <SquarePen />
              </IconButton>
            </RowTools>
          </div>
          <RunChat
            workflow={workflow.id}
            live={false}
            name={workflow.name}
            before={() => editor.save()}
          />
        </>
      ) : (
        <>
          <div className="px-3 pt-3">
            <ChoiceGroup
              label="Panel"
              size="sm"
              fill
              track="well"
              value={tab}
              options={tabs}
              onChange={editor.setTab}
            />
          </div>
          {tab === "chat" ? (
            <ChatTab />
          ) : tab === "toolbar" ? (
            <ToolbarTab />
          ) : tab === "editor" ? (
            <BlockTab />
          ) : (
            <CodeTab />
          )}
        </>
      )}
      {open === "variables" ? <VariablesDialog onClose={() => setOpen("")} /> : null}
      {open === "deploy" ? <DeployDialog onClose={() => setOpen("")} /> : null}
      {asking ? (
        <RunDialog
          fields={fields}
          values={given}
          onRun={start}
          onClose={() => editor.setAsking(false)}
        />
      ) : null}
    </div>
  );
}
