import { useRef, useState } from "react";
import {
  Button,
  Field,
  PaneLoading,
  SecretField,
  SettingsRow,
  SettingsSection,
  StateMark,
  StepPage,
  Text,
} from "@misty-ui/desktop";
import { Problems } from "@features/account/server-setup/Problems";
import type { TokenPermission } from "@features/account/server-setup/serverWizard";
import type { SetupStepProps } from "@features/account/server-setup/setupStepProps";
import { useServerCheck } from "@features/account/server-setup/useServerCheck";
import { openSystemExternalLink } from "@shared/platform/openExternalLink";

function Permissions({
  title,
  permissions,
  found,
}: {
  title: string;
  permissions: TokenPermission[];
  found: Map<string, boolean>;
}) {
  return (
    <SettingsSection title={title}>
      {permissions.map(({ name, level, why }) => (
        <SettingsRow key={name} compact label={name} description={why}>
          <Text size="meta" tone="muted">
            {level}
          </Text>
          {found.has(name) ? (
            <StateMark
              kind={found.get(name) ? "done" : "failed"}
              label={found.get(name) ? "The token has it" : "Missing from the token"}
            />
          ) : null}
        </SettingsRow>
      ))}
    </SettingsSection>
  );
}

/**
 * The token is checked once, then only waits in memory for the install, which hands it to the
 * person's own server.
 */
export function CloudflareStep({ page, info, progress, token, finish }: SetupStepProps) {
  const [checked, setChecked] = useState(() => token.has());
  const { check, error, busy, run, clear } = useServerCheck("cloudflare");
  // The token that didn't pass, to check again once it is fixed on Cloudflare.
  const failed = useRef("");

  const verify = async (value: string) => {
    failed.current = value;
    const answer = await run({ hostname: progress.hostname, token: value });
    if (answer?.ok) {
      token.keep(value);
      failed.current = "";
      setChecked(true);
    }
    return answer;
  };
  const save = async (value: string) => {
    const answer = await verify(value);
    if (!answer?.ok) throw new Error("This token can’t be used yet.");
  };
  const forget = () => {
    token.forget();
    failed.current = "";
    setChecked(false);
    clear();
  };

  const found = new Map(check?.facts.permissions?.map(({ name, ok }) => [name, ok] as const));
  const scoped = (scope: TokenPermission["scope"]) =>
    info.tokenPermissions.filter((permission) => permission.scope === scope);
  return (
    <StepPage
      {...page}
      title="Make a Cloudflare token"
      line="With it your server sets up its own address, connection and file storage. The token goes straight to your server, and Misty keeps no copy."
      actions={
        <>
          {!checked && (check || error) ? (
            <Button size="lg" disabled={busy} onClick={() => void verify(failed.current)}>
              Check again
            </Button>
          ) : null}
          <Button variant="primary" size="lg" disabled={!checked || busy} onClick={() => finish()}>
            Continue
          </Button>
        </>
      }
    >
      <Permissions title="For your account" permissions={scoped("Account")} found={found} />
      <Permissions
        title={`For ${check?.facts.zone || "your domain"} only`}
        permissions={scoped("Zone")}
        found={found}
      />
      <div>
        <Button onClick={() => void openSystemExternalLink(info.tokenUrl)}>Open Cloudflare</Button>
      </div>
      <Field label="Token" hint="Paste it, then press Enter to check it.">
        <SecretField
          label="Cloudflare token"
          saved={checked}
          savedText="Checked and ready"
          placeholder="Paste the token"
          removeWhat="Misty forgets it. The token itself stays in your Cloudflare account."
          onSave={save}
          onRemove={forget}
        />
      </Field>
      {busy ? <PaneLoading row label="Checking the token" /> : null}
      <Problems problems={check?.problems} error={error} />
    </StepPage>
  );
}
