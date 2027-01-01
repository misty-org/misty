import { Plus, X } from "lucide-react";
import {
  Button,
  Dialog,
  DialogBody,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
  IconButton,
  Input,
  OptionSelect,
} from "@misty-ui/desktop";
import type { Variable, VariableType } from "@misty/agent-kit/workflows";
import { useEditor, useWorkflow } from "./workflowEditor";
import { newId } from "./workflowGraph";

const types = [
  { value: "text", label: "Text" },
  { value: "number", label: "Number" },
  { value: "boolean", label: "Yes or no" },
  { value: "json", label: "JSON" },
];

/** Values every block can use and the Variables block can change while it runs. */
export function VariablesDialog({ onClose }: { onClose(): void }) {
  const editor = useEditor();
  const { variables, locked } = useWorkflow();
  const set = (next: Variable[], key?: string) =>
    editor.change((workflow) => ({ ...workflow, variables: next }), key);
  const change = (id: string, change: Partial<Variable>) =>
    set(
      variables.map((each) => (each.id === id ? { ...each, ...change } : each)),
      `variable.${id}`,
    );
  return (
    <Dialog open onOpenChange={(open) => !open && onClose()}>
      <DialogContent size="lg" layout="scroll">
        <DialogHeader>
          <DialogTitle>Variables</DialogTitle>
          <DialogDescription>
            Every block can use them by typing &lt;variable. A run starts with these values.
          </DialogDescription>
        </DialogHeader>
        <DialogBody>
          <div className="flex flex-col gap-2">
            {variables.map((variable) => (
              <div
                key={variable.id}
                className="grid grid-cols-[1fr_8rem_2fr_auto] items-center gap-2"
              >
                <Input
                  aria-label="Name"
                  placeholder="Name"
                  value={variable.name}
                  disabled={locked}
                  onChange={(event) =>
                    change(variable.id, { name: event.target.value.replace(/[^\w]/g, "") })
                  }
                />
                <OptionSelect
                  aria-label="Type"
                  value={variable.type}
                  options={types}
                  disabled={locked}
                  onValueChange={(type) => change(variable.id, { type: type as VariableType })}
                />
                <Input
                  aria-label="Value"
                  placeholder="Value"
                  value={variable.value}
                  disabled={locked}
                  onChange={(event) => change(variable.id, { value: event.target.value })}
                />
                <IconButton
                  size="sm"
                  label="Remove"
                  disabled={locked}
                  onClick={() => set(variables.filter((each) => each.id !== variable.id))}
                >
                  <X />
                </IconButton>
              </div>
            ))}
            <div>
              <Button
                variant="quiet"
                icon={Plus}
                disabled={locked}
                onClick={() =>
                  set([...variables, { id: newId(), name: "", type: "text", value: "" }])
                }
              >
                Add a variable
              </Button>
            </div>
          </div>
        </DialogBody>
      </DialogContent>
    </Dialog>
  );
}
