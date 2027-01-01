import {
  editedPlanNote,
  MOST_PLAN_STEPS,
  PLAN_STEP_DETAIL,
  PLAN_STEP_TITLE,
  planSteps,
  withPlanSteps,
  type PlanStep,
} from "@misty/agent-kit/plans/planSteps";
import {
  BottomSheet,
  Button,
  ButtonPair,
  ChoiceGroup,
  IconButton,
  Text,
  TextField,
} from "@misty-ui/mobile";
import { ArrowDown, ArrowUp, Plus, Trash2 } from "lucide-react-native";
import { useMemo, useState } from "react";
import { View } from "react-native";

type Row = PlanStep & { key: number };

/** Changes a plan before it is approved. The agent gets the changed plan and shows it again. */
export function EditPlanSheet({
  open,
  markdown,
  onClose,
  onSend,
}: {
  open: boolean;
  markdown: string;
  onClose: () => void;
  /** Answers whether it was sent. */
  onSend: (note: string) => Promise<boolean>;
}) {
  const parts = useMemo(() => planSteps(markdown), [markdown]);
  const [as, setAs] = useState<"steps" | "text">(parts ? "steps" : "text");
  const [steps, setSteps] = useState<Row[]>(
    () => parts?.steps.map((step, key) => ({ ...step, key })) ?? [],
  );
  const [text, setText] = useState(markdown);
  const [busy, setBusy] = useState(false);
  const written = as === "steps" && parts ? withPlanSteps(parts, steps) : text;
  const changed =
    written.trim() !== (parts ? withPlanSteps(parts, parts.steps) : markdown).trim() &&
    written.trim() !== markdown.trim();
  const ready =
    changed &&
    (as === "text"
      ? Boolean(text.trim())
      : steps.length > 0 && steps.every((step) => step.title.trim()));
  const update = (key: number, change: Partial<PlanStep>) =>
    setSteps((rows) => rows.map((row) => (row.key === key ? { ...row, ...change } : row)));
  const move = (at: number, to: number) =>
    setSteps((rows) => rows.with(at, rows[to]!).with(to, rows[at]!));
  const add = () =>
    setSteps((rows) => [
      ...rows,
      { key: Math.max(-1, ...rows.map((row) => row.key)) + 1, title: "", detail: "" },
    ]);
  const show = (next: "steps" | "text") => {
    // Each view starts from what the other one made of the plan.
    if (next === "text") setText(written);
    else setSteps(planSteps(text)?.steps.map((step, key) => ({ ...step, key })) ?? steps);
    setAs(next);
  };
  const send = async () => {
    setBusy(true);
    if (await onSend(editedPlanNote(written))) onClose();
    setBusy(false);
  };
  return (
    <BottomSheet
      full
      open={open}
      onClose={() => !busy && onClose()}
      title="Edit plan"
      footer={
        <ButtonPair className="px-3 pt-4">
          <Button size="lg" variant="quiet" label="Cancel" disabled={busy} onPress={onClose} />
          <Button
            size="lg"
            variant="primary"
            label="Send changes"
            busy={busy}
            disabled={!ready}
            onPress={() => void send()}
          />
        </ButtonPair>
      }
    >
      <View className="gap-4 px-3 pb-3">
        <Text size="meta" tone="muted" className="px-1">
          The agent gets your version and shows it again before it starts.
        </Text>
        {parts && planSteps(text) ? (
          <ChoiceGroup
            label="Edit the plan as"
            value={as}
            options={[
              { value: "steps", label: "Steps" },
              { value: "text", label: "Whole plan" },
            ]}
            onChange={show}
          />
        ) : null}
        {as === "text" ? (
          <TextField
            multiline
            label="Plan"
            value={text}
            onChangeText={setText}
            textAlignVertical="top"
            style={{ minHeight: 320 }}
          />
        ) : (
          <>
            {steps.map((step, index) => (
              <View key={step.key} className="gap-1.5">
                <View className="flex-row items-center">
                  <Text
                    size="meta"
                    tone="muted"
                    weight="medium"
                    className="flex-1 px-1"
                  >{`Step ${index + 1}`}</Text>
                  {index ? (
                    <IconButton
                      label={`Move step ${index + 1} up`}
                      icon={ArrowUp}
                      onPress={() => move(index, index - 1)}
                    />
                  ) : null}
                  {index < steps.length - 1 ? (
                    <IconButton
                      label={`Move step ${index + 1} down`}
                      icon={ArrowDown}
                      onPress={() => move(index, index + 1)}
                    />
                  ) : null}
                  {steps.length > 1 ? (
                    <IconButton
                      label={`Remove step ${index + 1}`}
                      icon={Trash2}
                      onPress={() => setSteps((rows) => rows.filter((row) => row.key !== step.key))}
                    />
                  ) : null}
                </View>
                {/* What the agent wrote can be longer than a new step may be, and is never cut. */}
                <TextField
                  multiline
                  label={`Step ${index + 1}, what to do`}
                  placeholder="What to do"
                  value={step.title}
                  maxLength={Math.max(PLAN_STEP_TITLE, step.title.length)}
                  onChangeText={(title) => update(step.key, { title: title.replace(/\n+/g, " ") })}
                />
                <TextField
                  multiline
                  label={`Step ${index + 1}, details`}
                  placeholder="Details (optional)"
                  value={step.detail}
                  maxLength={Math.max(PLAN_STEP_DETAIL, step.detail.length)}
                  onChangeText={(detail) => update(step.key, { detail })}
                />
              </View>
            ))}
            {steps.length < MOST_PLAN_STEPS ? (
              <Button
                variant="quiet"
                icon={Plus}
                label="Add step"
                className="self-start"
                onPress={add}
              />
            ) : null}
          </>
        )}
      </View>
    </BottomSheet>
  );
}
