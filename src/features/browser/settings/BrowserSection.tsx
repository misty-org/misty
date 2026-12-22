// Adapted from Orca BrowserSearchEngineSetting (Lovecast Inc., MIT) and
// T3 IntegrationsSettings/BrowserSearchEngineSetting (T3 Tools Inc., see NOTICE).
import { DesktopSettingsRow, openSettings, type SettingsContentProps } from "@/features/settings";
import {
  booleanSetting,
  DropdownControl,
  stringSetting,
  SwitchControl,
} from "@/features/settings/SettingsControls";
import { useState } from "react";
import { Button, notify } from "@misty/ui";
import { personStore } from "@/features/browser/place/browser_tabs";
import { hasTauriInternals } from "@/shared/platform/tauri";
import {
  defaultDisplay,
  zoomOptions,
  appearanceOptions,
  viewportOptions,
  pageAppearance,
  pageZoom,
  pageViewport,
} from "./browser_display";
import { browserSearchEngine, browserSearchOptions } from "@/features/browser/browser_search";
import { BrowserProfileManager } from "./BrowserProfileManager";
import { CookieImportDialog } from "./CookieImportDialog";

export function BrowserSection({ document, working, onSettingChange }: SettingsContentProps) {
  const [importStore, setImportStore] = useState("");
  const page = defaultDisplay(document);
  const engine = browserSearchEngine(
    stringSetting(document, "general", "browser_search_engine", "google"),
  );
  const history = booleanSetting(document, "general", "browser_session_history", true);
  return (
    <>
      <DesktopSettingsRow
        label="Default viewport"
        description="Fit the pane or preview a device’s page size in person-controlled tabs and local previews."
      >
        <DropdownControl
          value={page.viewport}
          options={viewportOptions}
          disabled={working}
          onValueChange={(value) =>
            onSettingChange("general", "browser_page_viewport", pageViewport(value))
          }
        />
      </DesktopSettingsRow>
      <DesktopSettingsRow
        label="Default browser zoom"
        description="Used for sites without a zoom setting in this browser view."
      >
        <DropdownControl
          value={String(page.zoom)}
          options={zoomOptions}
          disabled={working}
          onValueChange={(value) =>
            onSettingChange("general", "browser_page_zoom", pageZoom(Number(value)))
          }
        />
      </DesktopSettingsRow>
      <DesktopSettingsRow
        label="Website appearance"
        description="Choose the color scheme requested from sites that support it."
      >
        <DropdownControl
          value={page.appearance}
          options={appearanceOptions}
          disabled={working}
          onValueChange={(value) =>
            onSettingChange("general", "browser_page_appearance", pageAppearance(value))
          }
        />
      </DesktopSettingsRow>
      <DesktopSettingsRow
        label="Default search engine"
        description="Used for text you submit in the built-in browser’s address bar."
      >
        <DropdownControl
          value={engine}
          options={browserSearchOptions}
          disabled={working}
          onValueChange={(value) =>
            onSettingChange("general", "browser_search_engine", browserSearchEngine(value))
          }
        />
      </DesktopSettingsRow>
      <DesktopSettingsRow
        label="Session history"
        description="Keep recent pages in memory for each browser view. Turning this off clears these suggestions. Open tabs stay available."
      >
        <SwitchControl
          checked={history}
          disabled={working}
          onChange={(value) => onSettingChange("general", "browser_session_history", value)}
        />
      </DesktopSettingsRow>
      <DesktopSettingsRow
        label="Suggested sites on new tabs"
        description="Start new tabs on this view’s frequent sites page. When off, new tabs start on Google."
      >
        <SwitchControl
          checked={history && booleanSetting(document, "general", "browser_suggest_sites", false)}
          disabled={working || !history}
          onChange={(value) => onSettingChange("general", "browser_suggest_sites", value)}
        />
      </DesktopSettingsRow>
      <DesktopSettingsRow
        label="Cookies and cache"
        description="Manage data saved by the built-in browser."
      >
        <Button variant="secondary" onClick={() => openSettings("website-data", "Browser data")}>
          Manage data
        </Button>
      </DesktopSettingsRow>
      {hasTauriInternals() && (
        <DesktopSettingsRow
          label="Import cookies"
          description="Bring your sign-ins from another browser on this computer."
        >
          <Button
            variant="secondary"
            onClick={() => {
              const store = personStore();
              if (store) setImportStore(store);
              else notify({ message: "Sign in to import cookies.", tone: "error" });
            }}
          >
            Import
          </Button>
        </DesktopSettingsRow>
      )}
      {importStore && (
        <CookieImportDialog
          name="your Browser"
          store={importStore}
          onClose={() => setImportStore("")}
        />
      )}
      <BrowserProfileManager />
    </>
  );
}
