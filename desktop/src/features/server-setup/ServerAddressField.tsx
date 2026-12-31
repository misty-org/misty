import { Button, ButtonStack, CodeBlock, Field, Input, Text } from "@misty-ui/desktop";
import { Problems } from "./Problems";
import type { ServerAddress } from "./useServerAddress";

/** Where the server is, whether it really is that one, and what stands in the way. */
export function ServerAddressField({ server }: { server: ServerAddress }) {
  const { address, busy, change, error, hostKey, problems, submit, trust } = server;
  return (
    <form
      noValidate
      className="grid gap-4"
      onSubmit={(event) => {
        event.preventDefault();
        void submit();
      }}
    >
      <Field label="Server address" hint="The same as you would use with SSH.">
        <Input
          value={address}
          placeholder="root@203.0.113.5"
          autoComplete="off"
          autoCapitalize="none"
          autoCorrect="off"
          spellCheck={false}
          disabled={busy}
          onChange={(event) => change(event.target.value)}
        />
      </Field>
      {hostKey ? (
        <div role="group" aria-label="Is this your server?" className="grid gap-2">
          <Text size="control" weight="medium">
            Is this your server?
          </Text>
          <Text size="meta" tone="muted" wrap>
            This computer hasn’t connected to it before. Your provider shows the same fingerprint
            for the right one.
          </Text>
          <CodeBlock wrap code={`${hostKey.type} ${hostKey.fingerprint}`} />
          <ButtonStack>
            <Button size="lg" disabled={busy} onClick={() => void trust()}>
              Trust this server
            </Button>
          </ButtonStack>
        </div>
      ) : null}
      <Problems problems={problems} error={error} />
    </form>
  );
}
