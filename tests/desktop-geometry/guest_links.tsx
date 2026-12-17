import { useState } from "react";
import { GuestLinksDialog, type GuestLinkSummary } from "@misty/ui";

export function GuestLinksFixture() {
  const [open, setOpen] = useState(true);
  const [copied, setCopied] = useState(false);
  const [enabled, setEnabled] = useState(true);
  const [links, setLinks] = useState<GuestLinkSummary[]>([]);
  if (!open) return <>Closed</>;
  return (
    <GuestLinksDialog
      spaceName="Misty"
      threadName={"Review-" + "thread".repeat(9)}
      administrator
      enabled={enabled}
      links={links}
      freshId={links.find((link) => link.status === "Active")?.id}
      copied={copied}
      onClose={() => setOpen(false)}
      onRefresh={() => {}}
      onCreate={async (options) => {
        setLinks([
          {
            id: "test",
            scope: options.scope,
            label: options.label || "QA",
            status: "Active",
            uses: 0,
            canRevoke: true,
            expiry: "Expires tomorrow",
          },
        ]);
        return true;
      }}
      onCopy={() => setCopied(true)}
      onRevoke={async () => {
        setLinks(links.map((link) => ({ ...link, status: "Revoked" })));
        return true;
      }}
      onEnabledChange={async (enabled) => {
        setEnabled(enabled);
        return true;
      }}
    />
  );
}
