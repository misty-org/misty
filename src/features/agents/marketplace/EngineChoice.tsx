import { useCallback, useRef, useState, type ReactNode } from "react";
import {
  Button,
  Checkbox,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  Mark,
  SettingsRow,
  SettingsSection,
} from "@misty/ui";

type Choice = { id: string; name: string };

type Asking = { title: string; engines: Choice[]; picked: string[] };

export function useEngineChoice(): {
  choose: (title: string, engines: Choice[]) => Promise<string[] | null>;
  dialog: ReactNode;
} {
  const [asking, setAsking] = useState<Asking | null>(null);
  const settle = useRef<((picked: string[] | null) => void) | null>(null);
  const finish = (picked: string[] | null) => {
    settle.current?.(picked);
    settle.current = null;
    setAsking(null);
  };
  const choose = useCallback((title: string, engines: Choice[]) => {
    if (engines.length <= 1) return Promise.resolve(engines.map((engine) => engine.id));
    return new Promise<string[] | null>((resolve) => {
      settle.current = resolve;
      setAsking({ title, engines, picked: engines.map((engine) => engine.id) });
    });
  }, []);
  const toggle = (id: string, on: boolean) =>
    setAsking((current) =>
      current
        ? {
            ...current,
            picked: on ? [...current.picked, id] : current.picked.filter((picked) => picked !== id),
          }
        : current,
    );
  const dialog = asking ? (
    <Dialog open onOpenChange={(open) => !open && finish(null)}>
      <DialogContent size="sm" aria-describedby={undefined}>
        <DialogHeader>
          <DialogTitle>{asking.title}</DialogTitle>
        </DialogHeader>
        <DialogBody>
          <SettingsSection>
            {asking.engines.map((engine) => (
              <SettingsRow
                key={engine.id}
                label={engine.name}
                leading={<Mark of={`engine:${engine.id}`} label={engine.name} size={18} />}
              >
                <Checkbox
                  checked={asking.picked.includes(engine.id)}
                  aria-label={engine.name}
                  onCheckedChange={(next) => toggle(engine.id, next === true)}
                />
              </SettingsRow>
            ))}
          </SettingsSection>
        </DialogBody>
        <DialogFooter>
          <Button variant="quiet" onClick={() => finish(null)}>
            Cancel
          </Button>
          <Button
            variant="primary"
            disabled={!asking.picked.length}
            onClick={() => finish(asking.picked)}
          >
            Get
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  ) : null;
  return { choose, dialog };
}
