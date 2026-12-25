import { Button, ConfirmSheet, EmptyState, Field, GroupRow, Notice, PasswordField, RowGroup, SectionHeading, Text } from "@misty/ui-native";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { useEffect, useRef, useState } from "react";
import { View } from "react-native";
import { reasonOf } from "@/model/reason";
import { keepAccount, nameAccount, removeAccount, signIn, useStorage } from "@/places/storage_accounts";
import { removalOf, storageServices, type StorageClient } from "@/places/storage_services";
import type { Pages } from "@/shell/pages";
import { phoneWord } from "@/shell/this_phone";
import { NoAnswer } from "../../modules/session";
import {
  serverKey,
  setStorageClients,
  storageClients,
  trustServer,
  type AccountDetails,
  type ServerKey,
  type StorageAccount,
  type StorageClients,
} from "../../modules/session/storage";
import { SettingsPage } from "./SettingsPage";

const plain = { autoCapitalize: "none", autoCorrect: false, autoComplete: "off", spellCheck: false } as const;
type Props = NativeStackScreenProps<Pages, "StorageAccount">;

/** Adds a storage account, or changes one. */
export function StorageAccountScreen(props: Props) {
  const { service, id } = props.route.params;
  const { title, client } = storageServices[service];
  const accounts = useStorage((state) => state.accounts);
  const account = accounts?.find((item) => item.id === id);
  // It is gone from the list while this page still leaves.
  const [first] = useState(account);
  if (id && !first)
    return (
      <SettingsPage title={title} onBack={props.navigation.goBack}>
        <EmptyState title={`This account isn’t on this ${phoneWord} any more`} />
      </SettingsPage>
    );
  return client ? <SignInForm {...props} client={client} account={account ?? first} /> : <AddressForm {...props} account={account ?? first} />;
}

/** The end of an account's page: takes it off this phone. */
function RemoveRow({ account, onRemoved }: { account: StorageAccount; onRemoved: () => void }) {
  const [asking, setAsking] = useState(false);
  const question = removalOf(account);
  return (
    <>
      <RowGroup>
        <GroupRow acts danger label={question.confirm} onPress={() => setAsking(true)} />
      </RowGroup>
      <ConfirmSheet
        open={asking}
        onClose={() => setAsking(false)}
        {...question}
        danger
        onConfirm={async () => {
          await removeAccount(account.id);
          onRemoved();
        }}
      />
    </>
  );
}

/** An account of Google, Microsoft or Dropbox. The person signs in on their page, under their own app registration. */
function SignInForm({ navigation, route, client, account }: Props & { client: StorageClient; account?: StorageAccount }) {
  const { service } = route.params;
  const { title } = storageServices[service];
  const [clients, setClients] = useState<StorageClients>();
  const [name, setName] = useState(account?.name ?? "");
  const [clientId, setClientId] = useState("");
  const [secret, setSecret] = useState("");
  const [busy, setBusy] = useState<"save" | "sign in">();
  const [problem, setProblem] = useState<string>();
  const read = () => {
    setProblem(undefined);
    storageClients().then(
      (found) => {
        setClients(found);
        setClientId(found[client.id]);
      },
      (error: unknown) => setProblem(reasonOf(error)),
    );
  };
  // eslint-disable-next-line react-hooks/exhaustive-deps
  useEffect(read, []);
  const saveClient = async () => {
    const typed = clientId.trim();
    if (clients && typed === clients[client.id] && !secret.trim()) return;
    setClients(await setStorageClients({ [client.id]: typed, ...(secret.trim() ? { gdriveClientSecret: secret.trim() } : {}) }));
    setSecret("");
  };
  const act = async (what: "save" | "sign in", work: () => Promise<unknown>) => {
    setBusy(what);
    setProblem(undefined);
    try {
      await saveClient();
      await work();
      navigation.goBack();
    } catch (error) {
      // Closing the page is an answer, not a problem.
      if (!(error instanceof NoAnswer && error.why === "aborted")) setProblem(reasonOf(error));
    } finally {
      setBusy(undefined);
    }
  };
  const start = () => void act("sign in", () => signIn(service, name, account?.id));
  const ready = Boolean(clients && clientId.trim() && (!client.secret || clients.gdriveSecretSaved || secret.trim()));
  return (
    <SettingsPage
      title={account?.name ?? title}
      onBack={navigation.goBack}
      foot={
        account ? (
          <Button size="lg" variant="primary" label="Save" busy={busy === "save"} disabled={!clients || Boolean(busy)} onPress={() => void act("save", () => nameAccount(account.id, name))} />
        ) : (
          <Button size="lg" variant="primary" label="Sign in" busy={busy === "sign in"} disabled={!ready || Boolean(busy)} onPress={start} />
        )
      }
    >
      {problem ? <Notice tone="error" className="mx-3" message={problem} action={clients ? undefined : { label: "Try again", onPress: read }} /> : null}
      <View className="gap-4 px-3">
        <Field label="Name" placeholder={title} value={name} onChangeText={setName} />
      </View>
      {account ? (
        <RowGroup note={account.account ? `Signed in as ${account.account}` : undefined}>
          <GroupRow acts label="Sign in again" busy={busy === "sign in"} disabled={!ready || Boolean(busy)} onPress={start} />
        </RowGroup>
      ) : null}
      <View className="gap-4">
        <SectionHeading title="Your app registration" />
        <Text tone="muted" className="px-4">{client.how}</Text>
        <View className="gap-4 px-3">
          <Field {...plain} label={client.label} editable={Boolean(clients)} value={clientId} onChangeText={setClientId} />
          {client.secret ? (
            <PasswordField
              foreign
              label="Client secret"
              placeholder={clients?.gdriveSecretSaved ? "Leave empty to keep it" : "Paste the secret"}
              hint="From the same OAuth client."
              value={secret}
              onChangeText={setSecret}
            />
          ) : null}
        </View>
      </View>
      {account ? <RemoveRow account={account} onRemoved={navigation.goBack} /> : null}
    </SettingsPage>
  );
}

/** Here the person has only just typed what the service turned down. */
const refusal = (error: unknown) => (error instanceof NoAnswer && error.code === "signed_out" ? "It didn’t accept this sign-in. Check it and try again." : reasonOf(error));

/** A storage with an address and its own password or keys. It is tried before it is saved. */
function AddressForm({ navigation, route, account }: Props & { account?: StorageAccount }) {
  const { service } = route.params;
  const { title, fields, rootPlaceholder } = storageServices[service];
  const [name, setName] = useState(account?.name ?? "");
  const [root, setRoot] = useState(account?.root ?? "");
  const [values, setValues] = useState<Record<string, string>>(account?.options ?? {});
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState<string>();
  const [server, setServer] = useState<ServerKey>();
  const [asking, setAsking] = useState(false);
  const details = useRef<AccountDetails>(undefined);

  const finish = async () => {
    await keepAccount(details.current!);
    navigation.goBack();
  };
  const save = async () => {
    const missing = fields.find((field) => !field.optional && !(account && field.secret) && !values[field.key]?.trim());
    if (missing) return setProblem(`Fill in ${missing.label.toLowerCase()}.`);
    const options: Record<string, string> = {};
    const secrets: Record<string, string> = {};
    for (const field of fields) {
      const value = values[field.key]?.trim();
      if (value) (field.secret ? secrets : options)[field.key] = value;
    }
    details.current = { place: account?.id, service, name, root: root.trim(), options, secrets };
    setBusy(true);
    setProblem(undefined);
    try {
      if (service === "sftp") {
        const found = await serverKey(options.endpoint ?? "");
        if (found.standing === "changed") return setProblem(`This server’s key isn’t the one this ${phoneWord} knows for it, so Misty won’t connect.`);
        if (found.standing === "unknown") {
          setServer(found);
          return setAsking(true);
        }
      }
      await finish();
    } catch (error) {
      setProblem(refusal(error));
    } finally {
      setBusy(false);
    }
  };
  return (
    <SettingsPage
      title={account?.name ?? `Add ${title}`}
      onBack={navigation.goBack}
      foot={<Button size="lg" variant="primary" label={account ? "Save" : "Add"} busy={busy} disabled={busy} onPress={() => void save()} />}
    >
      {problem ? <Notice tone="error" className="mx-3" message={problem} /> : null}
      <View className="gap-4 px-3">
        <Field label="Name" placeholder={title} value={name} onChangeText={setName} />
        {fields.map((field) => {
          const line = {
            label: field.label,
            hint: field.hint,
            placeholder: account && field.secret ? "Leave empty to keep it" : field.placeholder,
            value: values[field.key] ?? "",
            onChangeText: (value: string) => setValues((now) => ({ ...now, [field.key]: value })),
          };
          // iOS can't hide a field with several lines, and a key without its lines isn't one.
          return field.secret && !field.long && !field.readable ? (
            <PasswordField foreign key={field.key} {...line} />
          ) : (
            <Field {...plain} key={field.key} {...line} multiline={field.long} keyboardType={field.key === "endpoint" ? "url" : undefined} />
          );
        })}
        <Field {...plain} label="Folder inside it" placeholder={rootPlaceholder ?? "/"} value={root} onChangeText={setRoot} />
      </View>
      {account ? <RemoveRow account={account} onRemoved={navigation.goBack} /> : null}
      <ConfirmSheet
        open={asking}
        onClose={() => setAsking(false)}
        title={server ? `Trust ${server.port === 22 ? server.host : `${server.host}:${server.port}`}?` : ""}
        body={`This ${phoneWord} hasn’t connected to this server before. Trust it only if this fingerprint matches the one whoever runs the server gives you.`}
        confirm="Trust"
        onConfirm={async () => {
          if (server) await trustServer(server);
          await finish().catch((error: unknown) => {
            throw new Error(refusal(error));
          });
        }}
      >
        <View className="gap-1 px-1">
          <Text size="meta" tone="muted">{server?.algorithm ?? ""}</Text>
          <Text selectable tone="bright">{server?.fingerprint ?? ""}</Text>
        </View>
      </ConfirmSheet>
    </SettingsPage>
  );
}
