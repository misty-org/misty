import { Plus } from "lucide-react";
import { permitSet, type Permit, type PermitWhom } from "@api/native/permit";
import { engineName } from "@misty/agent-kit/engines/engineNames";
import { Button, Disclosure, SearchablePicker } from "@misty-ui/desktop";
import { useEnginesList } from "@features/agents";
import { useBotsStore } from "@features/agents/sessions";
import { DesktopSettingsRow as Row } from "@features/settings";
import { openThreads } from "@shared/lib/threadFoldersPort";
import { PlaceRows, SpendingRows } from "./PermitRows";
import { noPart, partInShort } from "./permitWords";

const kinds: Record<PermitWhom["kind"], string> = {
  provider: "Agent",
  project: "Project",
  chat: "Chat",
  bot: "Bot",
};
const mostChats = 50;
const keyOf = ({ kind, id }: PermitWhom) => JSON.stringify([kind, id]);

const folderName = (path: string) => path.split(/[\\/]/).filter(Boolean).pop() ?? path;

/** Everyone and everything an exception can be for, by name. */
function useEveryone(): { whom: PermitWhom; name: string }[] {
  const engines = useEnginesList().data;
  const bots = useBotsStore((state) => state.botsById);
  const threads = openThreads();
  const folders = [...new Set(threads.map((thread) => thread.folderPath).filter(Boolean))];
  const some = (kind: PermitWhom["kind"], id: string, name: string) => ({
    whom: { kind, id },
    name,
  });
  return [
    ...(engines ?? [])
      .filter((engine) => engine.installed)
      .map((engine) => some("provider", engine.id, engineName(engine.id))),
    ...folders.map((folder) => some("project", folder, folderName(folder))),
    ...Object.values(bots)
      .filter((bot) => !bot.archived)
      .map((bot) => some("bot", bot.botId, bot.name)),
    ...threads.slice(0, mostChats).map((thread) => some("chat", thread.id, thread.title)),
  ];
}

/** What holds one agent, project, chat or Bot tighter than the rest. */
export function PermitExceptions({
  permit,
  working,
  change,
}: {
  permit: Permit;
  working: boolean;
  change(how: () => Promise<void>): Promise<void>;
}) {
  const everyone = useEveryone();
  const taken = new Set(permit.exceptions.map((one) => keyOf(one.for)));
  const left = everyone.filter((one) => !taken.has(keyOf(one.whom)));
  const add = (key: string) => {
    const picked = left.find((one) => keyOf(one.whom) === key);
    if (picked) void change(() => permitSet(picked.whom, picked.name, noPart));
  };
  return (
    <>
      {permit.exceptions.map((one) => (
        <Disclosure
          key={keyOf(one.for)}
          kind="row"
          title={`${one.name || one.for.id} (${kinds[one.for.kind].toLowerCase()})`}
        >
          <Row label="So far" description={partInShort(one.part, permit.currency)}>
            <Button
              disabled={working}
              onClick={() => void change(() => permitSet(one.for, one.name, null))}
            >
              Remove
            </Button>
          </Row>
          <PlaceRows
            exception
            part={one.part}
            working={working}
            onChange={(part) => void change(() => permitSet(one.for, one.name, part))}
          />
          <SpendingRows
            exception
            part={one.part}
            working={working}
            currency={permit.currency}
            onChange={(part) => void change(() => permitSet(one.for, one.name, part))}
          />
        </Disclosure>
      ))}
      <Row label="Add one" description="It can only be stricter than what holds for every agent.">
        <SearchablePicker
          label="Choose"
          icon={Plus}
          variant="secondary"
          disabled={working}
          options={left.map((one) => ({
            value: keyOf(one.whom),
            label: one.name,
            detail: kinds[one.whom.kind],
          }))}
          value={null}
          searchLabel="Search agents, projects, Bots and chats"
          emptyLabel="Nothing matches"
          align="end"
          onPick={add}
        />
      </Row>
    </>
  );
}
