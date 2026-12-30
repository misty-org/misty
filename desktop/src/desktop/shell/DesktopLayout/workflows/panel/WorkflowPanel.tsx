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
} from "@misty/ui";
import { inputsOf } from "@misty/workflows";
import { DeployDialog } from "@/desktop/shell/DesktopLayout/workflows/DeployDialog";
import { RunChat } from "@/desktop/shell/DesktopLayout/workflows/RunChat";
import { chatKey, startOver } from "@/desktop/shell/DesktopLayout/workflows/run_chat";
import { RunDialog } from "@/desktop/shell/DesktopLayout/workflows/RunDialog";
import { VariablesDialog } from "@/desktop/shell/DesktopLayout/workflows/VariablesDialog";
import {
  download,
  fileNameOf,
  workflowText,
} from "@/desktop/shell/DesktopLayout/workflows/workflow_files";
import {
  useEditor,
  useEditorState,
  useWorkflow,
  type PanelTab,
} from "@/desktop/shell/DesktopLayout/workflows/workflow_editor";
import { tidy } from "@/desktop/shell/DesktopLayout/workflows/tidy_workflow";
import { askHost, attempt } from "@/desktop/shell/DesktopLayout/workflows/workflow_host";
import { useList } from "@/desktop/shell/DesktopLayout/workflows/workflow_lists";
import { openPlace } from "@/desktop/shell/DesktopLayout/workflows/workflow_paths";
import { duplicateWorkflow } from "@/desktop/shell/DesktopLayout/workflows/workflow_actions";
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
  const [open, setOpen] = useState<"" | "variables" | "deploy" | "run">("");
  const [talking, setTalking] = useState(false);
  const [given, setGiven] = useState<Record<string, unknown>>({});
  const fields = inputsOf(workflow);
  const going = Boolean(run && !run.endedAt);
  const start = (input: Record<string, unknown>) => {
    setGiven(input);
    setOpen("");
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
        {going ? (
          <Button
            size="sm"
            variant="primary"
            icon={Square}
            onClick={() => void attempt(() => askHost("cancel", { run: run!.id }))}
          >
            Stop
          </Button>
        ) : (
          <Button
            size="sm"
            variant="primary"
            icon={Play}
            onClick={() => (fields.length ? setOpen("run") : start({}))}
          >
            Run
          </Button>
        )}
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
      {open === "run" ? (
        <RunDialog fields={fields} values={given} onRun={start} onClose={() => setOpen("")} />
      ) : null}
    </div>
  );
}
