import { useEffect, useState } from "react";
import { LayoutPanelLeft } from "lucide-react";
import {
  Button,
  ChoiceGroup,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  Pressable,
  Surface,
  Text,
  cn,
  notify,
} from "@misty-ui/desktop";
import { setSidebarSide, useDockingLayoutStore, type TabSide } from "@app/shell/dockingLayout";
import { readDensityPreset, writeDensityPreset, type DensityPreset } from "./appearanceExtras";

/** A side of the small preview: the sidebar, or an empty edge that takes it on a press. */
function PreviewSide({
  side,
  current,
  onMove,
}: {
  side: TabSide;
  current: boolean;
  onMove(): void;
}) {
  return (
    <Pressable
      wash={current ? undefined : "row"}
      onClick={onMove}
      className={cn(
        "flex w-24 items-center justify-center border-[var(--workbench-divider)] transition",
        side === "left" ? "border-r" : "border-l",
        current && "bg-tone-blue/20 text-tone-blue",
      )}
    >
      <Text
        size="caption"
        weight={current ? "medium" : undefined}
        tone={current ? undefined : "muted"}
      >
        {current ? "Sidebar" : "Move here"}
      </Text>
    </Pressable>
  );
}

export function LayoutEditorDialog({ open, onClose }: { open: boolean; onClose(): void }) {
  const initialLayout = useDockingLayoutStore((s) => s.initialLayout);
  const [sidebarSide, setSide] = useState<TabSide>(() => initialLayout.tabs);
  const [density, setDensity] = useState<DensityPreset>(() => readDensityPreset());

  useEffect(() => {
    if (!open) return;
    setSide(useDockingLayoutStore.getState().initialLayout.tabs);
    setDensity(readDensityPreset());
  }, [open]);

  const applyPlacement = (next: TabSide) => {
    setSide(next);
    setSidebarSide(next);
    notify({ message: `Sidebar moved to the ${next}.` });
  };

  const applyDensity = (next: DensityPreset) => {
    setDensity(next);
    writeDensityPreset(next);
    notify({ message: `Interface density set to ${next}.` });
  };

  return (
    <Dialog open={open} onOpenChange={(next) => !next && onClose()}>
      <DialogContent size="lg">
        <DialogHeader>
          <div className="flex items-center gap-2">
            <LayoutPanelLeft className="text-tone-blue" aria-hidden="true" />
            <DialogTitle>Visual Layout &amp; Density Editor</DialogTitle>
          </div>
        </DialogHeader>
        <DialogBody className="flex flex-col gap-4">
          <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
            <div className="flex flex-col gap-1.5">
              <Text size="caption" weight="medium">
                Sidebar
              </Text>
              <ChoiceGroup<TabSide>
                label="Sidebar"
                value={sidebarSide}
                onChange={applyPlacement}
                options={[
                  { value: "left", label: "Left" },
                  { value: "right", label: "Right" },
                ]}
              />
            </div>
            <div className="flex flex-col gap-1.5">
              <Text size="caption" weight="medium">
                Density preset
              </Text>
              <ChoiceGroup<DensityPreset>
                label="Interface density"
                value={density}
                onChange={applyDensity}
                options={[
                  { value: "compact", label: "Compact" },
                  { value: "default", label: "Default" },
                  { value: "comfortable", label: "Comfortable" },
                ]}
              />
            </div>
          </div>

          {/* Interactive miniature workspace preview */}
          <Surface tone="faint" radius="lg" className="flex flex-col gap-2 p-4">
            <Text size="caption" tone="muted">
              Click a side of the preview to move the sidebar there:
            </Text>
            <div className="flex h-44 flex-col overflow-hidden rounded-[var(--radius-md)] border border-[var(--workbench-divider)] bg-[var(--workbench-background)]">
              <div className="flex min-h-0 flex-1">
                <PreviewSide
                  side="left"
                  current={sidebarSide === "left"}
                  onMove={() => applyPlacement("left")}
                />
                <div
                  className={`flex flex-1 flex-col items-center justify-center ${
                    density === "compact"
                      ? "gap-1 p-2"
                      : density === "comfortable"
                        ? "gap-3 p-5"
                        : "gap-2 p-3"
                  }`}
                >
                  <div className="h-3 w-3/4 rounded bg-[var(--workbench-divider)]" />
                  <div className="h-3 w-1/2 rounded bg-[var(--workbench-divider)]" />
                  <Text size="micro" tone="muted">
                    Workspace ({density} density)
                  </Text>
                </div>
                <PreviewSide
                  side="right"
                  current={sidebarSide === "right"}
                  onMove={() => applyPlacement("right")}
                />
              </div>
            </div>
          </Surface>
        </DialogBody>
        <DialogFooter>
          <Button variant="primary" onClick={onClose}>
            Done
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
