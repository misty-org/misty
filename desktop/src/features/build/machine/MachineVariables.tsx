import { useState } from "react";
import {
  Button,
  Field,
  IconButton,
  Input,
  ListRow,
  notify,
  RowGroupSection,
  RowTools,
  SecretField,
  Text,
} from "@misty-ui/desktop";
import { Trash2 } from "lucide-react";
import { machineVariables, setMachineHosts, setMachineVariable } from "@misty/agent-kit/build/machines";
import { tellFailure, useMachineAction, useMachineRead, type MachineChat } from "./useMachine";

const NAME = /^[A-Za-z_][A-Za-z0-9_]*$/;
const HOST = /^(\*\.)?([a-z0-9]([a-z0-9-]*[a-z0-9])?\.)+[a-z0-9-]{2,}$/;

/** An address as the door knows it: the name alone, without how it is reached or a page on it. */
const hostIn = (typed: string) =>
  typed
    .trim()
    .toLowerCase()
    .replace(/^[a-z]+:\/\//, "")
    .replace(/[/?#].*$/, "")
    .replace(/:\d+$/, "");

/** What a folder's computers are given: variables, and the network addresses they may reach. */
export function MachineVariables({ chat, live }: { chat: MachineChat; live: boolean }) {
  const { folder, host } = chat;
  const { data, error, put } = useMachineRead(
    live ? `variables ${host} ${folder}` : null,
    () => machineVariables(folder, host),
    30_000,
    { host, folder },
  );
  const [name, setName] = useState("");
  const [address, setAddress] = useState("");
  const [problem, setProblem] = useState("");
  const { busy, run } = useMachineAction();
  if (!data)
    return error ? (
      <Text size="meta" tone="danger" wrap>
        {error}
      </Text>
    ) : null;

  const elsewhere = host ? ` Change them on ${chat.hostName}.` : "";
  const save = async (key: string, value: string | null) =>
    put(await setMachineVariable(folder, key, value));
  const saveHosts = async (hosts: string[], words: string) => {
    const before = data.hosts;
    const next = await run(() => setMachineHosts(folder, hosts));
    if (!next) return false;
    put(next);
    notify({
      message: words,
      action: {
        label: "Undo",
        onSelect: () => void setMachineHosts(folder, before).then(put).catch(tellFailure),
      },
    });
    return true;
  };
  const allow = async () => {
    const next = hostIn(address);
    if (!next) return;
    if (!HOST.test(next)) return setProblem("Write an address such as registry.npmjs.org");
    if (data.hosts.includes(next)) return setProblem("It is already allowed");
    if (await saveHosts([...data.hosts, next], `${next} is allowed`)) setAddress("");
  };
  const taken = data.variables.some((item) => item.name === name);
  const nameProblem = !name
    ? ""
    : taken
      ? "There is already one with this name"
      : NAME.test(name)
        ? ""
        : "Use letters, numbers and _, and don’t start with a number";

  return (
    <>
      <RowGroupSection
        title="Variables"
        count={data.variables.length}
        description={`Code that runs in this folder’s computers can read every variable here. The values are kept encrypted on ${host ? chat.hostName : "this computer"} and never shown again.${elsewhere}`}
      >
        {data.variables.map((item) =>
          host ? (
            <ListRow key={item.name} label={item.name} />
          ) : (
            <div key={item.name} className="px-3 py-1.5">
              <Field label={item.name}>
                <SecretField
                  label={item.name}
                  saved
                  savedText="Kept encrypted"
                  removeWhat="Computers that start from now on don’t get it."
                  onSave={(value) => save(item.name, value)}
                  onRemove={() => save(item.name, null)}
                />
              </Field>
            </div>
          ),
        )}
        {host ? null : (
          <div className="grid gap-2 px-3 py-2">
            <Field label="New variable" error={nameProblem}>
              <Input
                value={name}
                placeholder="DATABASE_URL"
                spellCheck={false}
                autoCapitalize="off"
                onChange={(event) => setName(event.target.value.trim())}
              />
            </Field>
            {name && !nameProblem ? (
              <Field label="Its value">
                <SecretField
                  key={name}
                  label={`Value of ${name}`}
                  saved={false}
                  placeholder="Paste the value"
                  onSave={async (value) => {
                    await save(name, value);
                    setName("");
                  }}
                  onRemove={() => undefined}
                />
              </Field>
            ) : null}
          </div>
        )}
      </RowGroupSection>
      <RowGroupSection
        title="Allowed addresses"
        count={data.hosts.length}
        description={`The addresses code in this folder’s computers may reach.${elsewhere}`}
      >
        {data.hosts.map((item) => (
          <ListRow
            key={item}
            label={item}
            trailing={
              host ? undefined : (
                <RowTools reveal="hover">
                  <IconButton
                    label={`Remove ${item}`}
                    disabled={busy}
                    onClick={() =>
                      void saveHosts(
                        data.hosts.filter((other) => other !== item),
                        `${item} is no longer allowed`,
                      )
                    }
                  >
                    <Trash2 />
                  </IconButton>
                </RowTools>
              )
            }
          />
        ))}
        {host ? null : (
          <div className="grid gap-2 px-3 py-2">
            <Field label="Allow an address" error={problem}>
              <Input
                value={address}
                placeholder="registry.npmjs.org"
                spellCheck={false}
                autoCapitalize="off"
                onChange={(event) => {
                  setAddress(event.target.value);
                  setProblem("");
                }}
                onKeyDown={(event) => {
                  if (event.key === "Enter" && !event.nativeEvent.isComposing) void allow();
                }}
              />
            </Field>
            <div className="flex">
              <Button size="sm" disabled={busy || !address.trim()} onClick={() => void allow()}>
                Allow
              </Button>
            </div>
          </div>
        )}
      </RowGroupSection>
    </>
  );
}
