import { reaches, type Answer, type PermitPart } from "@api/native/permit";
import { notify } from "@misty-ui/desktop";
import { DesktopSettingsRow as Row } from "@features/settings";
import { ChoiceControl, TextControl } from "@features/settings/SettingsControls";
import { amountText, answerOptions, centsOf, reachWords } from "./permitWords";

interface PartRowsProps {
  part: PermitPart;
  /** For one agent, project, chat or Bot, and not for every agent. */
  exception?: boolean;
  working: boolean;
  onChange(part: PermitPart): void;
}

/** Where agents may go, and what work the person didn't start may do. */
export function PlaceRows({ part, exception = false, working, onChange }: PartRowsProps) {
  const options = answerOptions(exception);
  return (
    <>
      {reaches.map((reach) => (
        <Row
          key={reach}
          label={reachWords[reach].label}
          description={exception ? undefined : reachWords[reach].description}
        >
          <ChoiceControl
            value={part.reach[reach] ?? "yes"}
            options={options}
            disabled={working}
            onValueChange={(answer) =>
              onChange({ ...part, reach: { ...part.reach, [reach]: answer as Answer } })
            }
          />
        </Row>
      ))}
      <Row
        label="Changes in work you didn't start"
        description={exception ? undefined : "A schedule, a mention, or another agent started it."}
      >
        <ChoiceControl
          value={part.alone ?? "yes"}
          options={options}
          disabled={working}
          onValueChange={(answer) => onChange({ ...part, alone: answer as Answer })}
        />
      </Row>
    </>
  );
}

/** What agents may spend without asking. */
export function SpendingRows({
  part,
  exception = false,
  working,
  currency,
  spent,
  onChange,
}: PartRowsProps & { currency: string; spent?: string }) {
  const amount = (field: "monthCents" | "purchaseCents") => (typed: string) => {
    const cents = centsOf(typed);
    if (cents === undefined) {
      notify({ message: "Write an amount up to 1,000,000, such as 25 or 9.50.", tone: "error" });
      return;
    }
    onChange({ ...part, [field]: cents });
  };
  const unset = exception ? "As others" : "Always ask";
  return (
    <>
      <Row label={`In 30 days, in ${currency}`} description={spent}>
        <TextControl
          value={amountText(part.monthCents)}
          placeholder={unset}
          disabled={working}
          onCommit={amount("monthCents")}
        />
      </Row>
      <Row label={`For one purchase, in ${currency}`}>
        <TextControl
          value={amountText(part.purchaseCents)}
          placeholder={exception ? unset : "No limit of its own"}
          disabled={working || (!exception && !part.monthCents)}
          onCommit={amount("purchaseCents")}
        />
      </Row>
    </>
  );
}
