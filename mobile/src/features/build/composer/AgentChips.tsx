import {
  effortLabel,
  effortNote,
  fastSpeed,
  modelEfforts,
  runsFast,
} from "@misty/agent-kit/engines/engineModels";
import type { EngineModeKind } from "@misty/agent-kit/engines/engineModes";
import type { EngineId } from "@misty/agent-kit/engines/engineNames";
import {
  AgentLogo,
  BottomSheet,
  Icon,
  Notice,
  OptionRow,
  PaneLoading,
  PropertyChip,
  SectionHeading,
  SwitchRow,
} from "@misty-ui/mobile";
import {
  ClipboardList,
  Shield,
  ShieldAlert,
  ShieldCheck,
  ShieldOff,
  type LucideIcon,
} from "lucide-react-native";
import { useState } from "react";
import { View } from "react-native";
import { useAgents, type AgentSettings } from "@/state/agentStore";
import type { Computer } from "@/state/types";

const modeIcons: Record<EngineModeKind, LucideIcon> = {
  asks: Shield,
  edits: ShieldCheck,
  auto: ShieldAlert,
  plans: ClipboardList,
  no_asking: ShieldOff,
};

type Props = { settings: AgentSettings; engine: EngineId; computer?: Computer };

/** The model and mode the next message uses, each opening what else can be picked. */
export function AgentChips({ settings, engine, computer }: Props) {
  const [open, setOpen] = useState<"model" | "mode">();
  const { model, effort, mode, modes, known } = settings;
  const mark = <AgentLogo agent={engine} />;
  // Gemini's own session decides its model.
  const picksModel = engine !== "gemini";
  return (
    <>
      <PropertyChip
        label="Model"
        value={
          !known
            ? "Model"
            : [model.label, effort && effortLabel(effort, model.current)].filter(Boolean).join(", ")
        }
        empty={!known}
        mark={mark}
        onPress={() => setOpen("model")}
      />
      {mode && modes.length > 1 ? (
        <PropertyChip
          label="Mode"
          value={mode.label}
          mark={<Icon icon={modeIcons[mode.kind]} size="detail" color="cream-muted" />}
          onPress={() => setOpen("mode")}
        />
      ) : null}
      <ModelSheet
        open={open === "model"}
        onClose={() => setOpen(undefined)}
        settings={settings}
        engine={engine}
        computer={computer}
        fixed={!picksModel}
      />
      <BottomSheet open={open === "mode"} onClose={() => setOpen(undefined)} title="Mode">
        <View accessibilityRole="radiogroup" accessibilityLabel="Mode" className="pb-2">
          {modes.map((item) => (
            <OptionRow
              key={item.id}
              label={item.label}
              mark={<Icon icon={modeIcons[item.kind]} color="cream-muted" />}
              selected={item.id === mode?.id}
              onPress={() => {
                settings.pickMode(item.id);
                setOpen(undefined);
              }}
            />
          ))}
        </View>
      </BottomSheet>
    </>
  );
}

function ModelSheet({
  open,
  onClose,
  settings,
  engine,
  computer,
  fixed,
}: Props & { open: boolean; onClose: () => void; fixed: boolean }) {
  const { model, effort, speed, known, loading, problem } = settings;
  const [failed, setFailed] = useState<string>();
  const { current } = model;
  const efforts = modelEfforts(engine, current);
  const fast = fastSpeed(engine, current);
  const main = model.list.filter((item) => item.section !== "more");
  const more = model.list.filter((item) => item.section === "more");
  const rows = (items: typeof main) =>
    items.map((item) => (
      <OptionRow
        key={item.id}
        label={item.label}
        line={item.detail ?? undefined}
        selected={item.id === model.value}
        onPress={() => settings.pickModel(item.id)}
      />
    ));
  const asleep = !computer?.online;
  const name = computer?.name ?? "Its computer";
  return (
    <BottomSheet open={open} onClose={onClose} title="Model">
      <View className="pb-2">
        {asleep ? (
          <Notice
            message={
              known
                ? `${name} is asleep or offline. These are the models it had last.`
                : `${name} is asleep or offline, so its models can’t be read.`
            }
            className="mx-3 mb-2"
          />
        ) : null}
        {fixed ? (
          <Notice message="The Gemini CLI uses its own default model." className="mx-3 mb-2" />
        ) : null}
        {!known && !asleep && (loading || problem) ? (
          <View className="h-40">
            <PaneLoading label="Loading models" problem={problem} onRetry={settings.reload} />
          </View>
        ) : null}
        <View accessibilityRole="radiogroup" accessibilityLabel="Model">
          {rows(main)}
          {more.length ? <SectionHeading title="More models" /> : null}
          {rows(more)}
        </View>
        {efforts.length ? (
          <View accessibilityRole="radiogroup" accessibilityLabel="Effort">
            <SectionHeading title="Effort" />
            {efforts.map((level) => (
              <OptionRow
                key={level}
                label={effortLabel(level, current)}
                detail={effortNote(level, current)}
                selected={level === effort}
                onPress={() => settings.pickEffort(level)}
              />
            ))}
          </View>
        ) : null}
        {fast && computer ? (
          <>
            <SectionHeading title="Speed" />
            <View className="mx-2">
              <SwitchRow
                label={fast.label}
                on={runsFast(engine, speed, fast.tier)}
                disabled={asleep}
                onChange={(on) => {
                  setFailed(undefined);
                  useAgents
                    .getState()
                    .setFast(computer.id, engine, fast.tier, on)
                    .catch((reason: Error) => setFailed(reason.message));
                }}
              />
            </View>
          </>
        ) : null}
        {failed ? <Notice tone="error" message={failed} className="mx-3 mt-2" /> : null}
      </View>
    </BottomSheet>
  );
}
