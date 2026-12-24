import { Button, EmptyState, Spinner, Text } from "@misty/ui-native";
import { useCallback, useEffect, useRef, useState, type ReactNode } from "react";
import { View } from "react-native";
import { FilesProblem, wasStopped } from "./source";
import { asProblem } from "./use_folder";

type State<Answer> = { answer?: Answer; problem?: FilesProblem; words?: string; looking: boolean };

/**
 * Looks at something that can take a while, and again whenever `look` is another one, so keep it with `useCallback`.
 * Leaving the page stops it, there and here.
 */
export function useLooking<Answer>(look: (signal: AbortSignal, told: (words: string) => void) => Promise<Answer>) {
  const [state, setState] = useState<State<Answer>>({ looking: true });
  const [tries, setTries] = useState(0);
  const turn = useRef<AbortController>(undefined);
  useEffect(() => {
    const now = new AbortController();
    turn.current = now;
    const told = (words: string) => !now.signal.aborted && setState((last) => ({ ...last, words }));
    void (async () => {
      setState((last) => ({ answer: last.answer, looking: true }));
      try {
        const answer = await look(now.signal, told);
        if (!now.signal.aborted) setState({ answer, looking: false });
      } catch (error) {
        if (!now.signal.aborted) setState((last) => ({ answer: last.answer, problem: asProblem(error), looking: false }));
      }
    })();
    return () => now.abort();
  }, [look, tries]);
  const again = useCallback(() => setTries((count) => count + 1), []);
  const stop = useCallback(() => {
    turn.current?.abort();
    setState((last) => ({ answer: last.answer, problem: new FilesProblem("stopped", "You stopped it before it was done."), looking: false }));
  }, []);
  return { ...state, again, stop };
}

/** What a page shows until it has its answer: how far it is, or why there is none. */
export function LookingState({ looking, words, problem, title, onAgain, onStop }: { looking: boolean; words?: string; problem?: FilesProblem; /** What it does, such as "Looking for duplicates". */ title: string; onAgain: () => void; onStop?: () => void }): ReactNode {
  if (problem && !looking)
    return <EmptyState title={wasStopped(problem) ? "Stopped" : `${title} didn't work`} line={problem.message} action={{ label: "Try again", onPress: onAgain }} />;
  return (
    <View className="flex-1 items-center justify-center gap-4 p-6">
      <Spinner label={title} size="leading" />
      <View className="items-center gap-1">
        <Text tone="bright" weight="medium" className="text-center">{title}</Text>
        {words ? <Text size="meta" tone="muted" className="text-center tabular-nums">{words}</Text> : null}
      </View>
      {onStop ? <Button label="Stop" onPress={onStop} /> : null}
    </View>
  );
}
