import { useState } from "react";
import { useCachedResource } from "@api/cache/cachedResource";
import { guardRuleSet, guardRulesList, type GuardRule } from "@api/native/guard";
import { Disclosure, ErrorState, PaneLoading, notify } from "@misty-ui/desktop";
import { DesktopSettingsRow as Row } from "@features/settings";
import { SwitchControl } from "@features/settings/SettingsControls";
import { errorText } from "@shared/lib/format";
import { hasTauriInternals } from "@shared/platform/tauri";

/** By the first part of a rule's id. */
const groups: Record<string, string> = {
  work: "Your work",
  machine: "This computer",
  "remote-code": "Shared code",
  infrastructure: "Databases and cloud",
  secrets: "Secrets",
  exfiltration: "Sending things out",
  "untrusted-code": "Code from outside",
  persistence: "Sign-in and startup",
};

/** What agents on this computer always ask about first. */
export function GuardSection() {
  const native = hasTauriInternals();
  const listing = useCachedResource(native ? "agents/guard-rules" : null, guardRulesList, {
    persist: "device",
  });
  const [working, setWorking] = useState("");
  const change = async (rule: GuardRule, on: boolean) => {
    setWorking(rule.id);
    try {
      await guardRuleSet(rule.id, on);
      await listing.reload();
    } catch (reason) {
      notify({ message: errorText(reason), tone: "error" });
    } finally {
      setWorking("");
    }
  };
  if (!native) return null;
  const rules = listing.data;
  if (!rules)
    return listing.error && !listing.loading ? (
      <ErrorState
        inline
        title="Couldn't read these rules"
        line="Something went wrong on this device. Try again in a moment."
        action={{ label: "Try again", onClick: () => void listing.reload() }}
      />
    ) : (
      <PaneLoading label="Always ask first" inline />
    );
  return Object.entries(groups).map(([group, name]) => {
    const own = rules.filter((rule) => rule.id.startsWith(`${group}/`));
    const on = own.filter((rule) => rule.on && !rule.offInNah).length;
    return (
      <Disclosure key={group} kind="row" title={`${name} · ${on} of ${own.length} on`}>
        {own.map((rule) => (
          <Row
            key={rule.id}
            label={rule.label}
            description={
              rule.offInNah ? "You turned this off in your own nah settings." : undefined
            }
          >
            <SwitchControl
              checked={rule.on && !rule.offInNah}
              disabled={rule.offInNah || working !== ""}
              onChange={(next) => void change(rule, next)}
            />
          </Row>
        ))}
      </Disclosure>
    );
  });
}
