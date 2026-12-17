import { Button, notify } from "@misty/ui";
import { invoke } from "@/native/invoke";
import { DesktopSettingsRow as Row, DesktopSettingsSection as Section } from "@/features/settings";
import { useProfileWindowStore, useSpaceWindowStore } from "@/features/app-windows";
import { useUserStore } from "@/features/account/core";
import { RequestTraces } from "./RequestTraces";
import { ResourceHistory } from "./ResourceHistory";

export function DiagnosticsSection() {
  const account = useUserStore((state) => state.me?.id || state.accountId);
  const profile = useProfileWindowStore((state) => state.profile.id);
  const space = useSpaceWindowStore((state) => state.identity.spaceId);
  const key = JSON.stringify([account, profile, space]);
  return (
    <>
      <RequestTraces key={"traces" + key} />
      <ResourceHistory key={"resources" + key} />
      <Section title="Crash reports">
        <Row label="Crash log">
          <Button
            variant="secondary"
            onClick={() =>
              void invoke("app_reveal_crash_log").catch(() =>
                notify({ message: "The crash log couldn't be shown. Try again.", tone: "error" }),
              )
            }
          >
            Show in folder
          </Button>
        </Row>
      </Section>
    </>
  );
}
