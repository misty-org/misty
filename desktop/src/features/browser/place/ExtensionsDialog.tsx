import { Pin, PinOff, Settings2, Trash2 } from "lucide-react";
import {
  Button,
  Dialog,
  DialogBody,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  EmptyState,
  ListRow,
  MenuItem,
  RowGroup,
  Switch,
  Text,
  useConfirmDelete,
} from "@misty-ui/desktop";
import { addTab } from "./browserTabs";
import { ExtensionIcon } from "./ExtensionIcon";
import {
  addExtension,
  answerExtension,
  extensionAbilities,
  needsRestart,
  openExtension,
  removeExtension,
  restartMisty,
  setExtensionOn,
  setExtensionPinned,
  storeAddress,
  useExtensions,
} from "./extensions";

/** Asks before an extension gets to do anything. */
export function AddExtensionDialog() {
  const extension = useExtensions((state) => state.asking);
  if (!extension) return null;
  const abilities = extensionAbilities(extension);
  return (
    <Dialog open onOpenChange={(open) => !open && void answerExtension(false)}>
      <DialogContent size="sm">
        <DialogHeader>
          <DialogTitle>Add {extension.name}?</DialogTitle>
          <DialogDescription>
            Misty loads extensions at startup. This extension will turn on the next time you restart
            Misty.{" "}
            {abilities.length ? "It can do the following." : "It asks for no special access."}
          </DialogDescription>
        </DialogHeader>
        {abilities.length ? (
          <Text
            as="ul"
            bare
            size="body"
            tone="bright"
            className="flex list-disc flex-col gap-1.5 pl-5"
          >
            {abilities.map((ability) => (
              <li key={ability}>{ability}</li>
            ))}
          </Text>
        ) : null}
        <DialogFooter>
          <Button variant="quiet" onClick={() => void answerExtension(false)}>
            Cancel
          </Button>
          <Button variant="primary" onClick={() => void answerExtension(true)}>
            Add
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

/** Every extension the person added, to turn on and off, set up and remove. */
export function ExtensionsDialog({ onClose }: { onClose(): void }) {
  const items = useExtensions((state) => state.items);
  const adding = useExtensions((state) => state.adding);
  const { confirm, dialog } = useConfirmDelete();
  const openStore = () => {
    onClose();
    addTab(storeAddress);
  };
  return (
    <Dialog open onOpenChange={(open) => !open && onClose()}>
      <DialogContent size="lg" layout="scroll" aria-describedby={undefined}>
        <DialogHeader>
          <DialogTitle>Extensions</DialogTitle>
        </DialogHeader>
        <DialogBody>
          {dialog}
          {items.length ? (
            <RowGroup>
              {items.map((extension) => (
                <ListRow
                  key={extension.id}
                  leading={<ExtensionIcon extension={extension} />}
                  label={extension.name}
                  description={
                    extension.missing
                      ? extension.canReinstall
                        ? "Extension files are missing"
                        : "Files missing. Add the original extension again."
                      : needsRestart(extension)
                        ? `Turns ${extension.enabled ? "on" : "off"} when Misty restarts`
                        : extension.description
                  }
                  trailing={
                    extension.missing ? (
                      extension.canReinstall ? (
                        <Button
                          variant="quiet"
                          disabled={adding}
                          onClick={() => {
                            onClose();
                            void addExtension(extension.id);
                          }}
                        >
                          Reinstall
                        </Button>
                      ) : null
                    ) : (
                      <Switch
                        aria-label={extension.name}
                        checked={extension.enabled}
                        onCheckedChange={(on) => void setExtensionOn(extension.id, on)}
                      />
                    )
                  }
                  menu={
                    <>
                      <MenuItem
                        icon={extension.pinned ? PinOff : Pin}
                        label={extension.pinned ? "Unpin from the sidebar" : "Pin to the sidebar"}
                        onSelect={() => void setExtensionPinned(extension.id, !extension.pinned)}
                      />
                      <MenuItem
                        icon={Settings2}
                        label="Options"
                        disabled={
                          extension.missing ||
                          !extension.enabled ||
                          !extension.optionsPath ||
                          !extension.running
                        }
                        onSelect={() => {
                          onClose();
                          openExtension(
                            extension,
                            document.querySelector("[data-browser-address]"),
                            true,
                          );
                        }}
                      />
                      <MenuItem
                        danger
                        icon={Trash2}
                        label="Remove"
                        onSelect={() =>
                          void confirm({
                            title: `Remove ${extension.name}?`,
                            what: extension.running
                              ? "Misty will remove its files now. Restart Misty to stop the running extension."
                              : "Misty will remove its installed files.",
                            confirmLabel: "Remove",
                            onConfirm: () => removeExtension(extension.id),
                          })
                        }
                      />
                    </>
                  }
                />
              ))}
            </RowGroup>
          ) : (
            <EmptyState title="No extensions yet" />
          )}
        </DialogBody>
        <DialogFooter>
          <Button variant="secondary" onClick={openStore}>
            Chrome Web Store
          </Button>
          {items.some(needsRestart) ? (
            <Button variant="primary" onClick={restartMisty}>
              Restart Misty
            </Button>
          ) : null}
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
