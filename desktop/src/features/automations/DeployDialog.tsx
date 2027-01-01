import { useCallback, useEffect, useState } from "react";
import { MoreHorizontal, Pencil, RotateCcw, Upload } from "lucide-react";
import {
  Badge,
  Button,
  Dialog,
  DialogBody,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuTrigger,
  IconButton,
  MenuItem,
  PaneLoading,
  RenameItemDialog,
  RowTools,
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
  Text,
  useConfirmDelete,
} from "@misty-ui/desktop";
import type { Workflow } from "@misty/agent-kit/workflows";
import { atText } from "./runWords";
import { isUnfinished, useEditor, useEditorState, useWorkflow } from "./workflowEditor";
import { asWorkflow } from "./workflowGraph";
import { askHost, attempt, onWorkflowEvent, type Version } from "./workflowHost";

/** The versions of the workflow and which one is live. */
export function DeployDialog({ onClose }: { onClose(): void }) {
  const editor = useEditor();
  const workflow = useWorkflow();
  const forms = useEditorState((state) => state.forms);
  const [versions, setVersions] = useState<Version[] | null>(null);
  const [renaming, setRenaming] = useState<Version | null>(null);
  const [busy, setBusy] = useState(false);
  const { confirm, dialog } = useConfirmDelete();
  const { id } = workflow;

  const read = useCallback(async () => {
    const found = await attempt(() => askHost<Version[]>("versions", { id }));
    if (found) setVersions(found);
  }, [id]);
  useEffect(() => {
    void read();
    return onWorkflowEvent((event) => {
      if (event.kind === "changed" && event.what === "workflows") void read();
    });
  }, [read]);

  const act = async (work: () => Promise<unknown>) => {
    setBusy(true);
    await attempt(work);
    await read();
    setBusy(false);
  };
  const deploy = (number?: number) =>
    act(async () => {
      await editor.save();
      await askHost("deploy", { id, number });
    });
  const live = versions?.find((version) => version.live);
  const unfinished = Object.values(workflow.blocks).filter((block) => isUnfinished(block, forms));

  return (
    <Dialog open onOpenChange={(open) => !open && onClose()}>
      <DialogContent size="lg" layout="scroll">
        <DialogHeader>
          <DialogTitle>Deploy {workflow.name}</DialogTitle>
          <DialogDescription>
            The live version starts by itself on this computer while Misty runs in the background,
            at its set times or when something happens. Its chat and other workflows use it too.
          </DialogDescription>
        </DialogHeader>
        <DialogBody>
          {unfinished.length ? (
            <Text size="control" tone="waiting" wrap>
              {unfinished.map((block) => block.name).join(", ")} still{" "}
              {unfinished.length === 1 ? "needs" : "need"} something before they can run.
            </Text>
          ) : null}
          {!versions ? (
            <PaneLoading label="Opening the versions" />
          ) : versions.length ? (
            <Table>
              <TableHeader>
                <TableRow>
                  <TableHead>Version</TableHead>
                  <TableHead>Deployed</TableHead>
                  <TableHead aria-label="Actions" />
                </TableRow>
              </TableHeader>
              <TableBody>
                {versions.map((version) => (
                  <TableRow key={version.number}>
                    <TableCell>
                      <span className="flex items-center gap-2">
                        <Text size="control">{version.name || `Version ${version.number}`}</Text>
                        {version.live ? <Badge tone="green">Live</Badge> : null}
                      </span>
                    </TableCell>
                    <TableCell>{atText(version.createdAt)}</TableCell>
                    <TableCell>
                      <RowTools>
                        <DropdownMenu>
                          <DropdownMenuTrigger asChild>
                            <IconButton label="Version actions">
                              <MoreHorizontal />
                            </IconButton>
                          </DropdownMenuTrigger>
                          <DropdownMenuContent align="end">
                            <MenuItem
                              icon={Upload}
                              label="Make live"
                              disabled={version.live || busy}
                              onSelect={() => void deploy(version.number)}
                            />
                            <MenuItem
                              icon={RotateCcw}
                              label="Open in the editor"
                              disabled={workflow.locked}
                              onSelect={() =>
                                void act(async () => {
                                  const old = await askHost<Workflow>("version.get", {
                                    id,
                                    number: version.number,
                                  });
                                  editor.change((now) => ({
                                    ...asWorkflow(old, now),
                                    name: now.name,
                                  }));
                                  onClose();
                                })
                              }
                            />
                            <MenuItem
                              icon={Pencil}
                              label="Rename"
                              onSelect={() => setRenaming(version)}
                            />
                          </DropdownMenuContent>
                        </DropdownMenu>
                      </RowTools>
                    </TableCell>
                  </TableRow>
                ))}
              </TableBody>
            </Table>
          ) : (
            <Text size="control" tone="muted" wrap>
              Nothing is deployed yet.
            </Text>
          )}
        </DialogBody>
        <DialogFooter>
          {live ? (
            <Button
              variant="danger"
              disabled={busy}
              onClick={() =>
                void confirm({
                  title: "Undeploy this workflow?",
                  what: "It doesn’t start by itself any more. Its versions stay.",
                  confirmLabel: "Undeploy",
                  onConfirm: () => act(() => askHost("undeploy", { id })),
                })
              }
            >
              Undeploy
            </Button>
          ) : null}
          <Button variant="primary" disabled={busy} onClick={() => void deploy()}>
            {live ? "Update" : "Deploy"}
          </Button>
        </DialogFooter>
        {dialog}
        {renaming ? (
          <RenameItemDialog
            title="Rename version"
            initialName={renaming.name}
            onClose={() => setRenaming(null)}
            onConfirm={async (name) => {
              await askHost("version.name", { id, number: renaming.number, name });
              await read();
            }}
          />
        ) : null}
      </DialogContent>
    </Dialog>
  );
}
