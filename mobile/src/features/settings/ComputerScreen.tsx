import { engineName } from "@misty/agent-kit/engines/engineNames";
import { askApp } from "@misty/agent-kit/host/appRequests";
import type { ComputerRequests, ComputerSettingId } from "@misty/agent-kit/host/computerRequests";
import { hostStopTurn, hostTransport } from "@misty/agent-kit/host/hostRequests";
import type { HostEngineSession, HostRunsResult } from "@misty/agent-kit/host/hostTypes";
import {
  AgentLogo,
  ActionSheet,
  ConfirmSheet,
  EmptyState,
  Field,
  GroupRow,
  Icon,
  Notice,
  PaneLoading,
  RowGroup,
  SectionHeading,
  SwitchRow,
  type ActionRow,
} from "@misty-ui/mobile";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { FolderLock, History, Monitor, Square, Unplug } from "lucide-react-native";
import { useCallback, useState, type ReactNode } from "react";
import { View } from "react-native";
import { useAttempt } from "@/features/account/useAttempt";
import { agoText } from "@/features/account/words";
import { useAccount } from "@/state/accountStore";
import { useStore } from "@/state/store";
import type { Pages } from "@/app/shell/pages";
import { phoneWord } from "@/app/shell/thisPhone";
import { ComputerAgents } from "./ComputerAgents";
import { conversationOf, mergeMethods, readCap, writingStyles } from "./computerWords";
import { SettingsPage } from "./SettingsPage";
import { useAsked } from "./useAsked";

type Answer = ComputerRequests["computer.settings"]["answer"];
type Change = (id: ComputerSettingId, value: string | boolean | number) => void;
type Typed = {
  id: ComputerSettingId;
  title: string;
  value: string;
  hint: string;
  read: (text: string) => string | number | undefined;
};
type Picking = { label: string; rows: ActionRow[] };

/** One computer: what works on it now, its agents, and its own settings. */
export function ComputerScreen({ route, navigation }: NativeStackScreenProps<Pages, "Computer">) {
  const { id } = route.params;
  const computer = useAccount((state) => state.computers?.find((item) => item.id === id));
  if (!computer)
    return (
      <SettingsPage title="Computer" onBack={navigation.goBack}>
        <EmptyState title="This computer was removed" />
      </SettingsPage>
    );
  return (
    <SettingsPage title={computer.name} onBack={navigation.goBack}>
      <RowGroup
        note={computer.online ? undefined : "Its settings can be read and changed when it is back."}
      >
        <GroupRow
          label={computer.main ? "Main computer" : "Computer"}
          icon={Monitor}
          tone={computer.online ? "done" : "muted"}
          value={computer.online ? "Online" : `Last seen ${agoText(computer.lastSeenAt)}`}
        />
      </RowGroup>
      {computer.online ? (
        <>
          <Working id={id} />
          <Part title="Agents">
            <ComputerAgents id={id} online />
          </Part>
          <Settings id={id} />
          <RowGroup>
            <GroupRow
              label="Approvals and folders"
              icon={FolderLock}
              onPress={() => navigation.navigate("ComputerPermissions", { id })}
            />
            <GroupRow
              label="Control log"
              icon={History}
              onPress={() => navigation.navigate("ComputerLog", { id })}
            />
          </RowGroup>
          <Access id={id} name={computer.name} />
        </>
      ) : null}
    </SettingsPage>
  );
}

function Part({ title, children }: { title: string; children: ReactNode }) {
  return (
    <View>
      <SectionHeading title={title} />
      {children}
    </View>
  );
}

/** The agents that work there now. Any of them can be stopped. */
function Working({ id }: { id: string }) {
  const ask = useCallback(() => hostTransport().request<HostRunsResult>(id, "runs.list", {}), [id]);
  const { value, problem, reload } = useAsked(ask);
  const conversations = useStore((state) => state.conversations);
  const [stopping, setStopping] = useState<HostEngineSession>();
  const [asked, setAsked] = useState(false);
  const titleOf = (item: HostEngineSession) =>
    conversationOf(item.session, conversations)?.title || engineName(item.engine);
  const working = value?.engines.filter((item) => item.open_turn);
  return (
    <Part title="Working now">
      {!working ? (
        <PaneLoading
          label="Asking what is running"
          problem={problem}
          onRetry={() => void reload()}
        />
      ) : (
        <RowGroup>
          {working.length ? null : <GroupRow label="Nothing is running" />}
          {working.map((item) => (
            <GroupRow
              key={item.session}
              acts
              label={titleOf(item)}
              lines={1}
              line={item.folder?.split(/[\\/]/).findLast(Boolean)}
              face={<AgentLogo agent={item.engine} />}
              end={<Icon icon={Square} size="detail" color="cream-muted" />}
              value={item.waiting.length ? "Needs you" : engineName(item.engine)}
              onPress={() => {
                setStopping(item);
                setAsked(true);
              }}
            />
          ))}
        </RowGroup>
      )}
      <ConfirmSheet
        danger
        open={asked}
        onClose={() => setAsked(false)}
        title={`Stop ${stopping ? titleOf(stopping) : "this agent"}?`}
        body="What it changed so far stays."
        confirm="Stop"
        onConfirm={async () => {
          if (stopping) await hostStopTurn(id, { session: stopping.session });
          await reload();
        }}
      />
    </Part>
  );
}

function Settings({ id }: { id: string }) {
  const ask = useCallback(() => askApp(id, "computer.settings", {}), [id]);
  const { value, setValue, problem, reload } = useAsked(ask);
  const { problem: refused, attempt } = useAttempt();
  const [picking, setPicking] = useState<Picking>();
  const [open, setOpen] = useState(false);
  const [typed, setTyped] = useState<Typed>();
  const [typing, setTyping] = useState(false);
  const [text, setText] = useState("");
  if (!value)
    return (
      <PaneLoading label="Reading its settings" problem={problem} onRetry={() => void reload()} />
    );
  const { settings, engines, keepAwake } = value;

  const save = async (
    next: Answer,
    change: ComputerRequests["computer.settings.change"]["args"],
  ) => {
    setValue(next);
    try {
      await askApp(id, "computer.settings.change", change);
    } catch (error) {
      // It shows what the computer really has again.
      await reload();
      throw error;
    }
  };
  const changed = (setting: ComputerSettingId, to: string | boolean | number): Answer => ({
    ...value,
    settings: { ...settings, [setting]: to },
  });
  const change: Change = (setting, to) =>
    void attempt(() => save(changed(setting, to), { id: setting, value: to }));
  const pick = (
    label: string,
    setting: ComputerSettingId,
    choices: readonly (readonly [value: string | number, label: string, face?: ReactNode])[],
  ) => {
    setPicking({
      label,
      rows: choices.map(([to, name, face]) => ({
        label: name,
        face,
        selected: settings[setting] === to,
        onPress: () => change(setting, to),
      })),
    });
    setOpen(true);
  };
  const type = (next: Typed) => {
    setTyped(next);
    setText(next.value);
    setTyping(true);
  };
  const capRow = (
    setting: "agents.turn_token_cap" | "agents.turn_cost_cap",
    label: string,
    line: string,
    most: number,
    whole: boolean,
  ) => (
    <GroupRow
      acts
      label={label}
      line={line}
      value={
        settings[setting] ? `${whole ? "" : "$"}${settings[setting].toLocaleString()}` : "No cap"
      }
      onPress={() =>
        type({
          id: setting,
          title: label,
          value: settings[setting] ? String(settings[setting]) : "",
          hint: "Leave it empty for no cap.",
          read: (said) => readCap(said, most, whole),
        })
      }
    />
  );
  const engine =
    engines.find((item) => item.id === settings["agents.default_engine"]) ?? engines[0];
  const read = typed?.read(text);
  return (
    <>
      {refused ? <Notice tone="error" className="mx-3" message={refused} /> : null}
      <Part title="How agents work">
        <RowGroup>
          <GroupRow
            acts
            label="Default agent"
            face={engine ? <AgentLogo agent={engine.id} name={engine.name} /> : undefined}
            value={engine?.name ?? "None ready"}
            disabled={!engines.length}
            onPress={() =>
              pick(
                "Default agent",
                "agents.default_engine",
                engines.map(
                  (item) =>
                    [
                      item.id,
                      item.name,
                      <AgentLogo key={item.id} agent={item.id} name={item.name} />,
                    ] as const,
                ),
              )
            }
          />
          <SwitchRow
            label="Send again once a usage limit resets"
            line="For work outside a conversation."
            on={settings["agents.resume_after_limit"]}
            onChange={(on) => change("agents.resume_after_limit", on)}
          />
          <GroupRow
            acts
            label="Nested worker depth"
            line="How many levels of workers an agent can start. Each one needs your approval."
            value={String(settings["agents.nested_worker_max_depth"])}
            onPress={() =>
              pick(
                "Nested worker depth",
                "agents.nested_worker_max_depth",
                [1, 2, 3, 4].map((depth) => [depth, String(depth)] as const),
              )
            }
          />
          {capRow(
            "agents.turn_token_cap",
            "Stop a turn past this many tokens",
            "Claude Code and Codex.",
            1e8,
            true,
          )}
          {capRow(
            "agents.turn_cost_cap",
            "Stop a turn past this cost",
            "Claude Code, in US dollars.",
            1e4,
            false,
          )}
          <SwitchRow
            label="Keep it awake"
            line="While an agent works."
            on={keepAwake}
            onChange={(on) =>
              void attempt(() => save({ ...value, keepAwake: on }, { keepAwake: on }))
            }
          />
        </RowGroup>
      </Part>
      <Part title="Worktrees and Git">
        <RowGroup>
          <SwitchRow
            label="Start worktrees from the remote"
            on={settings["app.worktrees.start_from_remote"]}
            onChange={(on) => change("app.worktrees.start_from_remote", on)}
          />
          <GroupRow
            acts
            label="Branch prefix"
            value={settings["app.worktrees.branch_prefix"] || "None"}
            onPress={() =>
              type({
                id: "app.worktrees.branch_prefix",
                title: "Branch prefix",
                value: settings["app.worktrees.branch_prefix"],
                hint: "Put before the name of each new worktree’s branch.",
                read: (said) => said.trim(),
              })
            }
          />
          <GroupRow
            acts
            label="Commit messages"
            value={writingStyles[settings["app.git.writing_style"] as keyof typeof writingStyles]}
            onPress={() =>
              pick(
                "Commit messages",
                "app.git.writing_style",
                // Its own words are written on the computer, so it is only offered once they are used.
                Object.entries(writingStyles).filter(
                  ([style]) => style !== "custom" || settings["app.git.writing_style"] === "custom",
                ),
              )
            }
          />
          <SwitchRow
            label="Follow pull request templates"
            on={settings["app.git.templates"]}
            onChange={(on) => change("app.git.templates", on)}
          />
          <SwitchRow
            label="Create draft pull requests"
            on={settings["app.git.draft"]}
            onChange={(on) => change("app.git.draft", on)}
          />
          <GroupRow
            acts
            label="Preferred merge method"
            value={mergeMethods[settings["app.git.merge"] as keyof typeof mergeMethods]}
            onPress={() =>
              pick("Preferred merge method", "app.git.merge", Object.entries(mergeMethods))
            }
          />
        </RowGroup>
      </Part>
      <ActionSheet
        open={open}
        onClose={() => setOpen(false)}
        label={picking?.label ?? ""}
        rows={picking?.rows ?? []}
      />
      <ConfirmSheet
        open={typing}
        onClose={() => setTyping(false)}
        title={typed?.title ?? ""}
        confirm="Save"
        disabled={read === undefined}
        onConfirm={() =>
          typed && read !== undefined
            ? save(changed(typed.id, read), { id: typed.id, value: read })
            : undefined
        }
      >
        {(submit) => (
          <Field
            autoFocus
            label={typed?.title ?? ""}
            hint={typed?.hint}
            error={read === undefined ? "That number is too large or isn’t one." : undefined}
            value={text}
            autoCapitalize="none"
            autoCorrect={false}
            keyboardType={typed?.id === "app.worktrees.branch_prefix" ? "default" : "decimal-pad"}
            maxLength={100}
            onChangeText={setText}
            onSubmitEditing={submit}
          />
        )}
      </ConfirmSheet>
    </>
  );
}

function Access({ id, name }: { id: string; name: string }) {
  const [asked, setAsked] = useState(false);
  return (
    <RowGroup>
      <GroupRow
        acts
        danger
        label="Turn off control from other devices"
        icon={Unplug}
        onPress={() => setAsked(true)}
      />
      <ConfirmSheet
        danger
        open={asked}
        onClose={() => setAsked(false)}
        title={`Turn off control of ${name}?`}
        body={`This ${phoneWord} and your other devices can’t run agents, use terminals or read files there anymore. You can turn it on again only on ${name}.`}
        confirm="Turn off"
        onConfirm={() => askApp(id, "computer.access.off", {})}
      />
    </RowGroup>
  );
}
