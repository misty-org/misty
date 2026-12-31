import { Button, QuestionPanel } from "@misty-ui/mobile";
import { useDoing } from "@/model/asked";

/** For an agent that didn't answer when it was asked to stop. */
export function ForceStop({ agent, onForce }: { agent: string; onForce: () => Promise<void> }) {
  const { doing, problem, run } = useDoing();
  return (
    <QuestionPanel
      title={`${agent} hasn’t stopped`}
      line="It didn’t answer the request to stop. Force stop ends its process."
      error={problem}
      actions={
        <Button
          size="lg"
          variant="danger"
          label="Force stop"
          busy={Boolean(doing)}
          onPress={() => void run("force", onForce)}
        />
      }
    />
  );
}
