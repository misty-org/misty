import { Button, InlineLink, SettingsRow, SettingsSection, StepPage } from "@misty-ui/desktop";
import type { SetupStepProps } from "@features/account/server-setup/setupStepProps";

const needs = [
  {
    label: "A server",
    description:
      "A small Linux computer that is always on, rented by the month. 2 CPU cores, 2 GB of memory and an encrypted disk are enough. Often $5 to $20 a month.",
  },
  {
    label: "A domain",
    description: "A web address you own, such as example.com. Often $10 to $20 a year.",
  },
  {
    label: "A Cloudflare account",
    description:
      "It connects your server to the internet and keeps your files. It’s free, but file storage asks for a payment method, even inside its free allowance.",
  },
];

/** What it costs and which accounts it takes, before anything is rented. */
export function StartStep({
  page,
  finish,
  onUseMisty,
}: SetupStepProps & { onUseMisty?: () => void }) {
  return (
    <StepPage
      {...page}
      title="Before you start"
      line="You need three things. Misty installs the rest and checks every step."
      actions={
        <Button variant="primary" size="lg" onClick={() => finish()}>
          Continue
        </Button>
      }
      foot={
        onUseMisty ? (
          <>
            Misty’s own server needs none of this.{" "}
            <InlineLink onClick={onUseMisty}>Use Misty’s server</InlineLink>
          </>
        ) : undefined
      }
    >
      <SettingsSection>
        {needs.map((need) => (
          <SettingsRow key={need.label} {...need} />
        ))}
      </SettingsSection>
    </StepPage>
  );
}
