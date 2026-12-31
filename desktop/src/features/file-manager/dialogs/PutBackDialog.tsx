import { useState } from "react";
import {
  Button,
  ChoiceGroup,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  ListRow,
  RowGroupSection,
  Text,
} from "@misty-ui/desktop";
import type { PutBackDoubt } from "@/features/file-access";
import { countText } from "@/features/file-manager/format";
import { nameOf } from "@/features/file-manager/model";

export type PutBackChoice = "back" | "move" | "leave";
export type PutBackAnswers = Record<string, PutBackChoice>;

type Why = PutBackDoubt["why"];

const move = { value: "move", label: "Move to a folder" } as const;
const leave = { value: "leave", label: "Leave in the Trash" } as const;

const asks: Record<
  Why,
  {
    title: string;
    line: string;
    options: readonly { value: PutBackChoice; label: string }[];
  }
> = {
  unknown: {
    title: "Not known where from",
    line: "The Trash doesn't say where these were.",
    options: [leave, move],
  },
  gone: {
    title: "Folder is gone",
    line: "The folder these were in isn't there any more.",
    options: [leave, move, { value: "back", label: "Make it again" }],
  },
  taken: {
    title: "Name is taken",
    line: "Something else has the name now. It stays as it is.",
    options: [leave, move, { value: "back", label: "Keep both" }],
  },
};

const order: Why[] = ["taken", "gone", "unknown"];

/** What to do with items that can't simply go back where they were. */
export function PutBackDialog({
  doubts,
  onDone,
}: {
  doubts: PutBackDoubt[];
  onDone(answers: PutBackAnswers | null): void;
}) {
  const [chosen, setChosen] = useState<Record<Why, PutBackChoice>>({
    taken: "back",
    gone: "back",
    unknown: "move",
  });
  return (
    <Dialog open onOpenChange={(open) => !open && onDone(null)}>
      <DialogContent size="md" layout="scroll" aria-describedby={undefined}>
        <DialogHeader>
          <DialogTitle>{`${countText(doubts.length)} can't simply go back`}</DialogTitle>
        </DialogHeader>
        <DialogBody>
          <div className="flex flex-col gap-4 py-1">
            {order.map((why) => {
              const items = doubts.filter((doubt) => doubt.why === why);
              if (!items.length) return null;
              const ask = asks[why];
              return (
                <div key={why} className="flex flex-col gap-2">
                  <RowGroupSection title={ask.title}>
                    {items.map((item) => (
                      <ListRow
                        key={item.id}
                        label={item.name}
                        description={item.folder ? `Was in ${nameOf(item.folder)}` : undefined}
                      />
                    ))}
                  </RowGroupSection>
                  <Text size="meta" tone="muted" wrap>
                    {ask.line}
                  </Text>
                  <ChoiceGroup
                    label={ask.title}
                    value={chosen[why]}
                    options={ask.options}
                    onChange={(choice) => setChosen((now) => ({ ...now, [why]: choice }))}
                    fill
                  />
                </div>
              );
            })}
          </div>
        </DialogBody>
        <DialogFooter>
          <Button variant="quiet" onClick={() => onDone(null)}>
            Cancel
          </Button>
          <Button
            variant="primary"
            onClick={() =>
              onDone(Object.fromEntries(doubts.map((doubt) => [doubt.id, chosen[doubt.why]])))
            }
          >
            Continue
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
