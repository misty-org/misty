import { useEffect, useState } from "react";
import {
  Button,
  CodeBlock,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  notify,
  RenameItemDialog,
  Text,
  useConfirmDelete,
} from "@misty/ui";
import { outsideAgentsApi, type MadeOutsideAgent, type OutsideAgent } from "@/features/files";
import {
  DesktopSettingsRow as SettingsRow,
  DesktopSettingsRowSkeleton,
  type SettingsContentProps,
} from "@/features/settings";
import { formatDate, messageOf } from "./format";

function MadeDialog({ made, onClose }: { made: MadeOutsideAgent; onClose(): void }) {
  return (
    <Dialog open onOpenChange={(open) => !open && onClose()}>
      <DialogContent size="md" aria-describedby={undefined}>
        <DialogHeader>
          <DialogTitle>{`Connect ${made.agent.name}`}</DialogTitle>
        </DialogHeader>
        <DialogBody>
          <div className="grid gap-3">
            <Text as="p" size="meta" tone="muted" wrap className="m-0">
              Add this to the agent's MCP settings. Misty shows the token only now. The agent
              reaches nothing until you lend it a folder from Files.
            </Text>
            <CodeBlock code={made.config} language="json" />
          </div>
        </DialogBody>
        <DialogFooter>
          <Button variant="primary" size="lg" onClick={onClose}>
            Done
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

export function OutsideAgentsSection(props: SettingsContentProps) {
  const [agents, setAgents] = useState<OutsideAgent[] | null>(null);
  const [naming, setNaming] = useState(false);
  const [made, setMade] = useState<MadeOutsideAgent | null>(null);
  const { confirm, dialog } = useConfirmDelete();

  const load = () =>
    void outsideAgentsApi.list().then(
      ([listed]) => setAgents(listed),
      () => setAgents([]),
    );
  useEffect(load, []);

  if (!agents) return <DesktopSettingsRowSkeleton label="Connect an agent" control="button" />;

  return (
    <>
      {agents.map((agent) => (
        <SettingsRow
          key={agent.id}
          label={agent.name}
          description={`Connected ${formatDate(agent.createdAt)}`}
        >
          <Button
            disabled={props.working}
            onClick={() =>
              void confirm({
                title: `Disconnect ${agent.name}?`,
                what: "Its token stops working and the folders lent to it are taken back.",
                confirmLabel: "Disconnect",
                onConfirm: async () => {
                  try {
                    await outsideAgentsApi.remove(agent.id);
                  } catch (cause) {
                    notify({
                      message: messageOf(cause, "It couldn't be disconnected."),
                      tone: "error",
                    });
                  }
                  load();
                },
              })
            }
          >
            Disconnect
          </Button>
        </SettingsRow>
      ))}
      <SettingsRow
        label="Connect an agent"
        description="Claude Code, Codex or Cursor running outside Misty, reaching only the folders you lend it."
      >
        <Button disabled={props.working} onClick={() => setNaming(true)}>
          Connect
        </Button>
      </SettingsRow>
      {naming ? (
        <RenameItemDialog
          title="Connect an agent"
          initialName=""
          confirmLabel="Connect"
          onConfirm={async (name) => {
            setMade(await outsideAgentsApi.create(name.trim()));
            load();
          }}
          onClose={() => setNaming(false)}
        />
      ) : null}
      {made ? <MadeDialog made={made} onClose={() => setMade(null)} /> : null}
      {dialog}
    </>
  );
}
