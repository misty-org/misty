import { useState } from "react";
import {
  Button,
  Disclosure,
  Field,
  InlineLink,
  Input,
  PaneLoading,
  StepPage,
} from "@misty-ui/desktop";
import { parseServerAddress } from "@features/account";
import { Problems } from "@features/account/server-setup/Problems";
import type { SetupStepProps } from "@features/account/server-setup/setupStepProps";
import { useServerCheck } from "@features/account/server-setup/useServerCheck";
import { openSystemExternalLink } from "@shared/platform/openExternalLink";

const cloudflareUrl = "https://dash.cloudflare.com/";

/** "https://Misty.example.com/" is misty.example.com. */
function hostnameOf(text: string): { hostname: string } | { error: string } {
  const parsed = parseServerAddress(text);
  return "error" in parsed ? parsed : { hostname: new URL(parsed.origin).hostname };
}

export function DomainStep({ page, progress, finish }: SetupStepProps) {
  const [text, setText] = useState(progress.hostname);
  const [typo, setTypo] = useState("");
  const { check, error, busy, run, clear } = useServerCheck("domain");
  const submit = async () => {
    if (busy) return;
    const found = hostnameOf(text);
    if ("error" in found) {
      setTypo(found.error);
      return;
    }
    setText(found.hostname);
    const answer = await run(found);
    if (answer?.ok) finish(found);
  };
  return (
    <StepPage
      {...page}
      title="Choose its address"
      line="A name on a domain you own. Everyone who uses your server types it once."
      actions={
        <Button
          variant="primary"
          size="lg"
          disabled={busy || !text.trim()}
          onClick={() => void submit()}
        >
          Check
        </Button>
      }
      foot="A new domain can take up to a day to work. You can leave, and Misty opens here again."
    >
      <form
        noValidate
        onSubmit={(event) => {
          event.preventDefault();
          void submit();
        }}
      >
        <Field label="Address" error={typo} hint="The domain has to be on Cloudflare.">
          <Input
            value={text}
            placeholder="misty.example.com"
            autoComplete="off"
            autoCapitalize="none"
            autoCorrect="off"
            spellCheck={false}
            disabled={busy}
            onChange={(event) => {
              setText(event.target.value);
              setTypo("");
              clear();
            }}
          />
        </Field>
      </form>
      {busy ? <PaneLoading row label="Checking the domain" /> : null}
      <Problems problems={check?.problems} error={error} />
      <Disclosure title="How do I put a domain on Cloudflare?">
        Add the domain in{" "}
        <InlineLink onClick={() => void openSystemExternalLink(cloudflareUrl)}>
          Cloudflare
        </InlineLink>{" "}
        on its free plan. It gives you two name servers. Set them at the company you bought the
        domain from. Once Cloudflare shows the domain as active, check it here again.
      </Disclosure>
    </StepPage>
  );
}
