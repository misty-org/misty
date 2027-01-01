import {
  Badge,
  Button,
  Mark,
  RowGroupStack,
  Separator,
  SidePanel,
  Text,
  hasMark,
} from "@misty-ui/desktop";
import { ExtensionDetails, type ExtensionDetailsProps } from "./ExtensionDetails";
import { kindLabel } from "./extensionItems";

/** Docked right-hand inspector for an extension, mounted in FramedPage's end column. */
export function ExtensionInspector({
  item,
  busy,
  readOnly,
  onClose,
  ...access
}: ExtensionDetailsProps & { onClose: () => void }) {
  const showMark = Boolean(item.mark && hasMark(item.mark));
  const canInstall = !readOnly && !item.installed && item.onPrimaryAction;
  const canUpdate = !readOnly && item.hasUpdate && item.onUpdate;
  const canUninstall = Boolean(item.installed && item.onUninstall && !item.builtin && !readOnly);

  return (
    <SidePanel label={`${item.name} details`} name={item.name} onClose={onClose}>
      <div className="misty-scrollbar-stable min-h-0 flex-1 overflow-y-auto px-4 py-4">
        <RowGroupStack>
          <div className="grid gap-2">
            {showMark ? (
              <div className="flex items-center gap-2">
                <Mark of={item.mark!} />
                <Badge>{kindLabel(item.kind)}</Badge>
              </div>
            ) : null}
            {item.description ? (
              <Text size="meta" tone="muted" wrap>
                {item.description}
              </Text>
            ) : null}
            {item.signIn ? (
              <Text size="meta" tone={item.signIn.problem ? "danger" : "muted"} wrap>
                {item.signIn.problem ?? "Finish signing in, in the browser on that computer."}
              </Text>
            ) : null}
          </div>

          <ExtensionDetails item={item} busy={busy} readOnly={readOnly} {...access} />
        </RowGroupStack>
      </div>

      {canUninstall || canInstall || canUpdate ? (
        <>
          <Separator />
          <div className="flex shrink-0 items-center justify-between gap-2 px-4 py-3">
            <div>
              {canUninstall ? (
                <Button
                  variant="danger"
                  disabled={busy}
                  onClick={() => {
                    void item.onUninstall?.();
                    onClose();
                  }}
                >
                  {item.connected ? "Disconnect" : "Uninstall"}
                </Button>
              ) : null}
            </div>
            <div className="flex items-center gap-2">
              {canInstall ? (
                <Button
                  variant="primary"
                  disabled={busy || item.securityVerdict === "blocked"}
                  onClick={() => void item.onPrimaryAction?.()}
                >
                  {item.url ? "Connect" : "Install"}
                </Button>
              ) : canUpdate ? (
                <Button variant="primary" disabled={busy} onClick={() => void item.onUpdate?.()}>
                  Update
                </Button>
              ) : null}
            </div>
          </div>
        </>
      ) : null}
    </SidePanel>
  );
}
