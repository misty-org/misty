import { useEffect } from "react";
import { Button, PaneLoading, StateMark } from "@misty-ui/desktop";
import { healthNames, type ServerStatus } from "@misty/core/account/serverInfo";
import { serverWizard, useServerActionStore, useServerCheck } from "@features/account/server-setup";
import { DesktopSettingsRow as Row } from "@features/settings";

/** What can be done to a server this computer reaches over SSH. */
export interface ServerReach {
  address: string;
  /** Reads the server's state again after it changed. */
  onChanged: () => void;
}

function useServerActions({ address, onChanged }: ServerReach) {
  const start = useServerActionStore((state) => state.start);
  const running = useServerActionStore((state) => state.runs[address]?.running ?? false);
  return {
    running,
    update: () => void start(address, "update", () => serverWizard.update(address)).then(onChanged),
    backUp: () => void start(address, "backup", () => serverWizard.backup(address)).then(onChanged),
  };
}

function UpdateButton({ reach }: { reach: ServerReach }) {
  const { running, update } = useServerActions(reach);
  return (
    <Button variant="primary" disabled={running} onClick={update}>
      Update
    </Button>
  );
}

function BackUpButton({ reach }: { reach: ServerReach }) {
  const { running, backUp } = useServerActions(reach);
  return (
    <Button variant="secondary" disabled={running} onClick={backUp}>
      Back up now
    </Button>
  );
}

function PartRow({ label, ok, detail }: { label: string; ok: boolean; detail: string }) {
  return (
    <Row label={label} description={detail || undefined}>
      <StateMark kind={ok ? "done" : "failed"} label={ok ? "Working" : "Needs a look"} />
    </Row>
  );
}

const versionLine = (version: string, latest: string, available: boolean) =>
  available ? `${version}. ${latest} is ready; Misty backs up before it updates.` : version;

const timeText = (at: string) => {
  const date = new Date(at);
  return at && !Number.isNaN(date.getTime())
    ? date.toLocaleString(undefined, { dateStyle: "medium", timeStyle: "short" })
    : "";
};

/** The owner's view of the server, as the server itself tells it. */
export function ServerStatusRows({ status, reach }: { status: ServerStatus; reach?: ServerReach }) {
  const { backups, health, update, version } = status;
  const last = timeText(backups.last_at);
  return (
    <>
      {health.map(({ id, ok, detail }) => (
        <PartRow key={id} label={healthNames[id] ?? id} ok={ok} detail={detail} />
      ))}
      <Row
        label="Last backup"
        description={[last || "None yet", backups.ok ? "" : backups.detail]
          .filter(Boolean)
          .join(". ")}
      >
        <StateMark
          kind={backups.ok ? "done" : "failed"}
          label={backups.ok ? "Backed up" : "Needs a look"}
        />
        {reach ? <BackUpButton reach={reach} /> : null}
      </Row>
      <Row label="Version" description={versionLine(version, update.latest, update.available)}>
        {reach && update.available ? <UpdateButton reach={reach} /> : null}
      </Row>
    </>
  );
}

/** The same over SSH, for when the server itself doesn't answer. */
export function ServerSshRows({ reach }: { reach: ServerReach }) {
  const { address } = reach;
  const { check, error, busy, run } = useServerCheck("health");
  const running = useServerActionStore((state) => state.runs[address]?.running ?? false);
  useEffect(() => {
    if (!running) void run({ address });
  }, [address, run, running]);
  const facts = check?.facts;
  return (
    <>
      {busy && !check ? <PaneLoading row label="Checking the server over SSH" /> : null}
      {facts?.services?.map(({ id, name, ok, detail }) => (
        <PartRow key={id} label={name} ok={ok} detail={detail} />
      ))}
      {facts?.version ? (
        <Row
          label="Version"
          description={versionLine(facts.version, facts.latest, facts.updateAvailable)}
        >
          {facts.updateAvailable ? <UpdateButton reach={reach} /> : null}
        </Row>
      ) : null}
      {check ? (
        <Row label="Backup" description="Misty can still back the server up over SSH.">
          <BackUpButton reach={reach} />
        </Row>
      ) : null}
      {check?.problems.map(({ what, fix }) => (
        <PartRow key={`${what}\n${fix}`} label={what} ok={false} detail={fix} />
      ))}
      {error ? <PartRow label="SSH didn’t work either" ok={false} detail={error} /> : null}
    </>
  );
}
