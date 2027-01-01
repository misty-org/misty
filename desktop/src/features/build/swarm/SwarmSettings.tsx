import { useRef, useState } from "react";
import {
  Input,
  PaneLoading,
  RowGroupStack,
  SettingsRow,
  SettingsSection,
  Text,
  Textarea,
} from "@misty-ui/desktop";
import {
  arrangeSwarm,
  changeSwarm,
  swarmTexts,
  type SwarmDetails,
  type SwarmSetup,
} from "@misty/agent-kit/build/swarms";
import { SwarmSetupFields } from "./SwarmSetupFields";
import { SwarmTemplates } from "./SwarmTemplates";
import { useSavedText, useSwarmAction, useSwarmRead, type SwarmPlace } from "./useSwarms";

type Texts = { goal: string; goal_cut: boolean; instructions: string };

/** A swarm's name, goal, limits and templates. Everything here saves itself. */
export function SwarmSettings({
  scope,
  place,
  swarm,
  live,
  onChanged,
}: {
  scope: string;
  place: SwarmPlace;
  swarm: SwarmDetails;
  live: boolean;
  onChanged(): Promise<void>;
}) {
  const { host, swarm: id } = place;
  const { data, error, refresh } = useSwarmRead(place, live ? "texts" : null, () =>
    swarmTexts({ swarm: id }, host),
  );
  if (!data)
    return (
      <PaneLoading
        label="Reading its settings"
        what="its settings"
        error={error}
        onRetry={() => void refresh()}
      />
    );
  return (
    <RowGroupStack>
      <Fields
        scope={scope}
        place={place}
        swarm={swarm}
        texts={data}
        onChanged={async () => {
          await Promise.all([refresh(), onChanged()]);
        }}
      />
      <SwarmTemplates host={host} swarm={id} title={swarm.title} live={live} />
    </RowGroupStack>
  );
}

function Fields({
  scope,
  place: { host, swarm: id },
  swarm,
  texts,
  onChanged,
}: {
  scope: string;
  place: SwarmPlace;
  swarm: SwarmDetails;
  texts: Texts;
  onChanged(): Promise<void>;
}) {
  const { act } = useSwarmAction(host);
  // What was just chosen shows at once, until the computer's next answer has it.
  const [chosen, setChosen] = useState<Partial<SwarmSetup>>({});
  const saving = useRef(0);
  const setup: SwarmSetup = { ...swarm.setup, instructions: texts.instructions, ...chosen };

  const change = async (next: Partial<SwarmSetup>) => {
    const before = Object.fromEntries(
      Object.keys(next).map((key) => [key, setup[key as keyof SwarmSetup]]),
    ) as Partial<SwarmSetup>;
    saving.current += 1;
    setChosen((current) => ({ ...current, ...next }));
    const saved = await act(() => changeSwarm({ swarm: id, ...next }, host), {
      id: `swarm-setup-${id}`,
      message: "Swarm changed",
      undo: async () => {
        await changeSwarm({ swarm: id, ...before }, host);
        void onChanged();
      },
    });
    if (saved) await onChanged();
    saving.current -= 1;
    if (saving.current === 0) setChosen({});
  };
  const write = (what: "title" | "goal", words: string, before: string) => {
    if (!words.trim()) return;
    void act(() => changeSwarm({ swarm: id, [what]: words }, host), {
      message: what === "title" ? "Swarm renamed" : "Goal changed",
      undo: async () => {
        await changeSwarm({ swarm: id, [what]: before }, host);
        void onChanged();
      },
    }).then((saved) => {
      if (saved) void onChanged();
    });
  };
  const title = useSavedText(swarm.title, (words, before) => write("title", words, before));
  const goal = useSavedText(texts.goal, (words, before) => write("goal", words, before));
  const section = useSavedText(
    swarm.section,
    (words) =>
      void act(() => arrangeSwarm({ swarm: id, section: words.trim() }, host)).then(
        () => void onChanged(),
      ),
  );
  return (
    <>
      <SettingsSection title="Swarm">
        <SettingsRow label="Name">
          <Input aria-label="Name" maxLength={100} {...title} />
        </SettingsRow>
        <SettingsRow label="Section" description="Groups swarms in the Build list.">
          <Input aria-label="Section" placeholder="None" maxLength={40} {...section} />
        </SettingsRow>
        <SettingsRow label="Goal" stacked>
          {texts.goal_cut ? (
            <Text size="control" wrap className="whitespace-pre-wrap">
              {texts.goal}
            </Text>
          ) : (
            <Textarea aria-label="Goal" rows={4} maxLength={5_000} {...goal} />
          )}
        </SettingsRow>
      </SettingsSection>
      <SwarmSetupFields
        scope={scope}
        host={host}
        setup={setup}
        mostRunning={swarm.most_running}
        onChange={(next) => void change(next)}
      />
    </>
  );
}
