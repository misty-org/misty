import { useEffect, useState } from "react";
import { useNavigate } from "react-router-dom";
import { RefreshCw } from "lucide-react";
import { ChoiceGroup, FramedBar, FramedPage, IconButton, SearchField, notify } from "@misty/ui";
import { useCachedResource } from "@/api/cache/cached_resource";
import { directAppsAPI, listenDirectApps } from "@/features/agents/connected-apps/direct_api";
import { openExternalLink } from "@/shared/platform/open_external_link";
import { globalPagePath } from "./shell_modes";
import { HubMcpView } from "./hub/HubMcpView";
import { HubSkillsView } from "./hub/HubSkillsView";

export type HubTab = "skills" | "mcp";

const HUB_TABS: readonly { value: HubTab; label: string }[] = [
  { value: "skills", label: "Skills" },
  { value: "mcp", label: "MCP" },
];

function hubTab(route: string): HubTab {
  const tab = new URLSearchParams(route.split("?")[1]?.split("#")[0] ?? "").get("tab");
  return tab === "mcp" ? "mcp" : "skills";
}

export function HubPage({ scope, route }: { scope: string; route: string }) {
  const navigate = useNavigate();
  const tab = hubTab(route);
  const [query, setQuery] = useState("");
  const [refreshToken, setRefreshToken] = useState(0);
  const { data: connections, reload } = useCachedResource(
    "direct-apps/connections",
    () => directAppsAPI.list(),
    { persist: "device" },
  );

  useEffect(() => {
    const stop = listenDirectApps((outcome) => {
      if (!outcome.ok)
        notify({ message: outcome.message ?? "The sign-in didn’t finish.", tone: "error" });
      void reload();
    });
    return () => {
      void stop.then((unlisten) => unlisten());
    };
  }, [reload]);

  return (
    <FramedPage
      toolbar={
        <FramedBar
          aria-label="Hub navigation"
          start={
            <ChoiceGroup<HubTab>
              label="Hub sections"
              track="bare"
              value={tab}
              onChange={(next) =>
                navigate(`${globalPagePath("hub")}?tab=${next}`, { replace: true })
              }
              options={HUB_TABS}
            />
          }
        >
          <div className="flex items-center gap-1.5">
            <SearchField
              value={query}
              onChange={(event) => setQuery(event.target.value)}
              onClear={() => setQuery("")}
              placeholder="Search"
              containerClassName="w-40 sm:w-52"
            />
            <IconButton
              label="Refresh"
              onClick={() => {
                setRefreshToken((value) => value + 1);
                void reload();
              }}
            >
              <RefreshCw />
            </IconButton>
          </div>
        </FramedBar>
      }
    >
      {tab === "skills" ? (
        <HubSkillsView key={scope} scope={scope} query={query} refreshToken={refreshToken} />
      ) : (
        <HubMcpView
          query={query}
          refreshToken={refreshToken}
          connectedApps={connections ?? []}
          onConnectMcp={async (entry) => {
            const { url } = await directAppsAPI.connect(entry.url, entry.name);
            await openExternalLink(url);
          }}
          onDisconnectMcp={async (id) => {
            await directAppsAPI.disconnect(id);
            await reload();
          }}
        />
      )}
    </FramedPage>
  );
}
