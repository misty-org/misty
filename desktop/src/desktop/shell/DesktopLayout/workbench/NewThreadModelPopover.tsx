import { useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import {
  AgentLogo,
  Button,
  Command,
  CommandEmpty,
  CommandGroup,
  CommandInput,
  CommandItem,
  CommandList,
  CommandSeparator,
  PaneLoading,
  Popover,
  PopoverContent,
  PopoverTrigger,
} from "@misty/ui";
import {
  useEnginesList,
  type InstalledTerminalAgent,
  type TerminalAgentId,
} from "@/features/agents";
import { openHubSection } from "@/shared/lib/hub_route";
import { CHAT_ENGINES, engineName, hasChat } from "@misty/work/engines/engine_names";
import { parseRemoteFolder } from "@misty/work/project/remote_folder";
import { useAgentsOn } from "./workspaces/elsewhere/agents_elsewhere";
import { availableExtraAgents, workspaceAgents } from "./workspaces/workspace_agent_catalog";

const cachedExtrasByScope = new Map<string, InstalledTerminalAgent[]>();

function PickerBody({
  scope,
  folderPath,
  onPick,
  onInstall,
}: {
  scope: string;
  folderPath: string;
  onPick(engine: TerminalAgentId): void;
  onInstall(): void;
}) {
  const hostId = parseRemoteFolder(folderPath)?.hostId;
  const engines = useEnginesList();
  const there = useAgentsOn(hostId);
  const [extras, setExtras] = useState<InstalledTerminalAgent[]>(
    () => cachedExtrasByScope.get(scope) ?? [],
  );
  const [query, setQuery] = useState("");
  const searchRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    if (hostId || !scope) return;
    let active = true;
    void availableExtraAgents(scope).then((found) => {
      cachedExtrasByScope.set(scope, found);
      if (active) setExtras(found);
    });
    return () => {
      active = false;
    };
  }, [hostId, scope]);

  const loading = hostId ? !there.agents && !there.error : engines.loading && !engines.data;

  const installedEngines = useMemo(() => {
    if (hostId) {
      return (there.agents ?? [])
        .filter((agent) => hasChat(agent.id))
        .map((agent) => ({ id: agent.id as TerminalAgentId, name: agent.name }));
    }
    return workspaceAgents(engines.data, extras)
      .filter((item) => item.installed && !item.unavailable)
      .map((item) => ({ id: item.id, name: item.name }));
  }, [engines.data, extras, hostId, there.agents]);

  const notInstalledEngines = useMemo(() => {
    if (hostId) return [];
    const installedIds = new Set<string>(installedEngines.map((item) => item.id));
    return [...CHAT_ENGINES]
      .filter((id) => !installedIds.has(id))
      .map((id) => ({ id: id as TerminalAgentId, name: engineName(id) }))
      .sort((a, b) => a.name.localeCompare(b.name));
  }, [hostId, installedEngines]);

  return (
    <Command label="New thread engine">
      <CommandInput
        ref={searchRef}
        value={query}
        onValueChange={setQuery}
        placeholder="Search engines"
        aria-label="Search engines"
        autoFocus
      />
      <CommandList>
        {loading ? (
          <PaneLoading label="Engines" inline />
        ) : (
          <>
            <CommandEmpty>No engines match</CommandEmpty>
            {installedEngines.length ? (
              <CommandGroup heading={notInstalledEngines.length ? "Installed" : undefined}>
                {installedEngines.map((engine) => (
                  <CommandItem
                    key={engine.id}
                    value={engine.id}
                    icon={<AgentLogo agent={engine.id} />}
                    label={engine.name}
                    keywords={[engine.name, engine.id]}
                    onSelect={() => onPick(engine.id)}
                  />
                ))}
              </CommandGroup>
            ) : null}
            {notInstalledEngines.length ? (
              <>
                {installedEngines.length ? <CommandSeparator /> : null}
                <CommandGroup heading="Not installed">
                  {notInstalledEngines.map((engine) => (
                    <CommandItem
                      key={engine.id}
                      value={engine.id}
                      icon={<AgentLogo agent={engine.id} />}
                      label={engine.name}
                      keywords={[engine.name, engine.id]}
                      end={
                        <Button variant="secondary" size="sm" onClick={onInstall}>
                          Install
                        </Button>
                      }
                      onSelect={onInstall}
                    />
                  ))}
                </CommandGroup>
              </>
            ) : null}
          </>
        )}
      </CommandList>
    </Command>
  );
}

/** Searchable popup menu shown before creating a new thread so the user picks the engine first. */
export function NewThreadModelPopover({
  scope,
  open,
  onOpenChange,
  folderPath,
  onSelect,
  children,
}: {
  scope: string;
  open: boolean;
  onOpenChange(open: boolean): void;
  folderPath: string;
  onSelect(engine: TerminalAgentId): void;
  children: ReactNode;
}) {
  return (
    <Popover open={open} onOpenChange={onOpenChange}>
      <PopoverTrigger asChild>{children}</PopoverTrigger>
      <PopoverContent align="start" side="right" kind="flush" size="sm" data-misty-layer-portal>
        {open ? (
          <PickerBody
            scope={scope}
            folderPath={folderPath}
            onPick={(engine) => {
              onOpenChange(false);
              onSelect(engine);
            }}
            onInstall={() => {
              onOpenChange(false);
              openHubSection("engines-clis");
            }}
          />
        ) : null}
      </PopoverContent>
    </Popover>
  );
}
