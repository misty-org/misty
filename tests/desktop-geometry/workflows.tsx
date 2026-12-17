import { useState } from "react";
import { Button, Textarea, WorkflowDefinitions, WorkflowInbox } from "@misty/ui";

const name = "Review-" + "very-long-repository-".repeat(5);
const file = name + ".ts";
const idle = () => {};

export function WorkflowsFixture() {
  const [open, setOpen] = useState(false);
  const [branch, setBranch] = useState("");
  const [activity, setActivity] = useState("");
  return (
    <section className="flex min-w-0 flex-col gap-3 p-4">
      <Button onClick={() => setOpen(true)}>Definitions</Button>
      <WorkflowInbox
        busy={false}
        loadOlder={() => setActivity("older")}
        runs={[1, 2].map((id) => ({
          id: String(id),
          name: name + id,
          workflow: "release",
          destination: "Agent on " + name,
          startedAt: "2026-12-0" + id + "T10:00:00Z",
          status: "waiting_approval",
          approval: { id: "review", title: "Inspect", count: 1, canApprove: true },
          steps: [
            {
              id: "review",
              name: "Inspect",
              status: "waiting_approval",
              message: "Read plan " + id + "\n" + name,
            },
          ],
          openThread: () => setActivity("thread " + id),
          decide: async (approve) => {
            setActivity(approve ? "approved" : "declined");
            return false;
          },
        }))}
      />
      {open && (
        <WorkflowDefinitions
          name={file}
          names={[file]}
          busy={false}
          dirty={false}
          editor={<Textarea aria-label="Source" readOnly value={"export default T3.workflow()"} />}
          status="Saved on this computer."
          summary={name}
          input={{
            fields: [{ kind: "string", name: "Branch" }],
            values: new Map([["Branch", branch]]),
            onChange: (_, value) => setBranch(value),
            error: branch ? undefined : "Enter a branch.",
          }}
          onClose={() => setOpen(false)}
          onUse={() => {
            setActivity("review " + branch);
            setOpen(false);
          }}
          onSelect={idle}
          onName={idle}
          onNew={idle}
          onImport={idle}
          onRefresh={idle}
          onReveal={idle}
          onReplace={idle}
          onReload={idle}
          onDelete={idle}
          onKeyDown={idle}
        />
      )}
      <output>{activity}</output>
    </section>
  );
}
