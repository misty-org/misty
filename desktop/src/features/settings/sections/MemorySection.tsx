import { RefreshCw } from "lucide-react";
import { useEffect, useState } from "react";
import {
  Button,
  Disclosure,
  ErrorState,
  notify,
  PaneLoading,
  RowGroup,
  SettingsRow,
  Switch,
  Text,
  useNow,
} from "@misty/ui";
import { agoText } from "@misty/work/files/file_kinds";
import { pageNames, refreshChoices, refreshLimits } from "@misty/work/memory/memory_brain";
import type {
  MemoryRefresh,
  MemoryRefreshPatch,
  PermissionDocument,
} from "@misty/work/memory/memory_types";
import { computerDevicesOf, useHostsStore } from "@/features/account";
import { engineModels, useEnginesList } from "@/features/agents/engines/engines_api";
import { memoryAPI } from "@/features/memory/memory_api";
import { usePermissionDocuments } from "@/features/memory/use_permission_documents";
import { DesktopSettingsRow as Row } from "@/features/settings/components/DesktopSettingsUI";
import { DropdownControl } from "@/features/settings/SettingsControls";
import { useSpacesStore, useWindowSpace } from "@/features/spaces";
import { errorText } from "@/shared/lib/format";

/** The engines that can sort memory without any tools. */
const sorters = ["claude", "codex"];

function lastRefresh(refresh: MemoryRefresh, now: number): string {
  if (!refresh.last_at) return "Not yet";
  const when = agoText(Date.parse(refresh.last_at), now);
  if (refresh.last_state === "failed") return `${when}, couldn't finish`;
  if (!refresh.last_learned) return `${when}, nothing new`;
  return `${when}, ${refresh.last_learned} new, ${refresh.last_tokens.toLocaleString()} tokens`;
}

function useModelChoices(refresh: MemoryRefresh | undefined) {
  const engines = useEnginesList();
  const [choices, setChoices] = useState<{ value: string; label: string }[]>([]);
  const ready = (engines.data ?? [])
    .filter((engine) => engine.installed && sorters.includes(engine.id))
    .map((engine) => engine.id)
    .join(" ");
  useEffect(() => {
    let current = true;
    void Promise.all(
      (ready ? ready.split(" ") : []).map(async (engine) =>
        (await engineModels(engine)).map((model) => ({
          value: `${engine} ${model.id}`,
          label: model.label,
        })),
      ),
    ).then((lists) => current && setChoices(lists.flat()));
    return () => {
      current = false;
    };
  }, [ready]);
  const value = refresh?.engine_id ? `${refresh.engine_id} ${refresh.model}` : "auto";
  const options = [{ value: "auto", label: "Automatic" }, ...choices];
  // The computer that refreshes may have a model this one doesn't.
  if (!options.some((option) => option.value === value))
    options.push({ value, label: refresh?.model || value.trim() });
  return { value, options };
}

function RefreshRows() {
  const now = useNow();
  const devices = useHostsStore((state) => state.devices);
  const loadDevices = useHostsStore((state) => state.load);
  const [refresh, setRefresh] = useState<MemoryRefresh>();
  const [problem, setProblem] = useState("");
  const model = useModelChoices(refresh);
  const load = () => {
    setProblem("");
    void memoryAPI
      .refresh()
      .then(setRefresh, (reason: unknown) => setProblem(errorText(reason)));
  };
  useEffect(() => {
    load();
    void loadDevices();
  }, [loadDevices]);
  if (problem)
    return (
      <ErrorState
        inline
        title="Memory settings couldn't load"
        line={problem}
        action={{ label: "Try again", icon: RefreshCw, onClick: load }}
      />
    );
  if (!refresh) return <PaneLoading label="Memory settings" inline />;
  const change = (patch: MemoryRefreshPatch) => {
    const before = refresh;
    setRefresh({ ...refresh, ...patch });
    void memoryAPI.updateRefresh(patch).then(setRefresh, (reason: unknown) => {
      setRefresh(before);
      notify({ message: errorText(reason), tone: "error" });
    });
  };
  const computers = computerDevicesOf(devices).filter(
    (device) => device.confirmed_at && !device.revoked_at,
  );
  return (
    <>
      <Row label="Refresh" description="Nothing new means nothing runs and nothing is spent.">
        <DropdownControl
          value={String(refresh.every_minutes)}
          options={refreshChoices.map(({ minutes, label }) => ({ value: String(minutes), label }))}
          onValueChange={(minutes) => change({ every_minutes: Number(minutes) })}
        />
      </Row>
      <Row label="Computer" description="Waits for this computer when it is off.">
        <DropdownControl
          value={refresh.device_id}
          options={[
            ...(refresh.device_id ? [] : [{ value: "", label: "Next one to open Misty" }]),
            ...computers.map((device) => ({ value: device.id, label: device.name || "Computer" })),
          ]}
          onValueChange={(device_id) => change({ device_id })}
        />
      </Row>
      <Row label="Model">
        <DropdownControl
          value={model.value}
          options={model.options}
          onValueChange={(value) => {
            const [engine_id = "", ...id] = value === "auto" ? [] : value.split(" ");
            change({ engine_id, model: id.join(" ") });
          }}
        />
      </Row>
      <Row label="Most to read each time">
        <DropdownControl
          value={String(refresh.token_limit)}
          options={[...new Set([...refreshLimits, refresh.token_limit])]
            .sort((a, b) => a - b)
            .map((limit) => ({ value: String(limit), label: `${limit.toLocaleString()} tokens` }))}
          onValueChange={(limit) => change({ token_limit: Number(limit) })}
        />
      </Row>
      <Row label="Last refresh" description={lastRefresh(refresh, now)}>
        <Button variant="secondary" onClick={() => change({ now: true })}>
          Refresh now
        </Button>
      </Row>
    </>
  );
}

function PageDocument({ document, spaceName, onRemember }: {
  document: PermissionDocument;
  spaceName: string;
  onRemember: ReturnType<typeof usePermissionDocuments>["remember"];
}) {
  const lines = [
    [`For everyone in ${spaceName}`, document.shared],
    ["Only for you", document.own],
    ["Never", document.never],
  ].filter(([, what]) => what);
  return (
    <Disclosure kind="row" title={pageNames[document.page]}>
      <div className="grid gap-2 px-2 pb-3">
        {lines.map(([who, what]) => (
          <div key={who} className="grid gap-0.5">
            <Text size="meta" tone="muted">
              {who}
            </Text>
            <Text size="control" wrap>
              {what}
            </Text>
          </div>
        ))}
        {document.places.length ? (
          <RowGroup>
            {document.places.map((place) => (
              <SettingsRow key={`${place.kind}:${place.id}`} label={place.name}>
                <Switch
                  aria-label={`Agents can remember ${place.name}`}
                  checked={place.remember}
                  disabled={!place.can_change}
                  onCheckedChange={(on) => onRemember(place.kind, place.id, on)}
                />
              </SettingsRow>
            ))}
          </RowGroup>
        ) : null}
      </div>
    </Disclosure>
  );
}

function RememberRows() {
  const spaces = useSpacesStore((state) => state.spaces);
  const windowSpace = useWindowSpace();
  const [chosen, setChosen] = useState("");
  const space = spaces.find((item) => item.id === chosen) ?? windowSpace ?? spaces[0];
  const { documents, problem, load, remember } = usePermissionDocuments(space?.id ?? "");
  if (!space) return null;
  return (
    <>
      <Row
        label="What agents can remember"
        description="Agents read this first. Anything private is never read."
      >
        <DropdownControl
          label="Space"
          value={space.id}
          options={spaces.map((item) => ({ value: item.id, label: item.name }))}
          onValueChange={setChosen}
        />
      </Row>
      {problem ? (
        <ErrorState
          inline
          title="This couldn't load"
          line={problem}
          action={{ label: "Try again", icon: RefreshCw, onClick: () => void load() }}
        />
      ) : documents ? (
        documents.map((document) => (
          <PageDocument
            key={document.page}
            document={document}
            spaceName={space.name}
            onRemember={remember}
          />
        ))
      ) : (
        <PaneLoading label="What agents can remember" inline />
      )}
    </>
  );
}

export function MemorySection() {
  return (
    <>
      <RefreshRows />
      <RememberRows />
    </>
  );
}

export default MemorySection;
