import "@app/setup/settingsSections";
import { describe, expect, it } from "vitest";
import type { DeviceSection } from "@shared/lib/devicesDialog";
import { hubSections, isHubSection, type HubSection } from "@shared/lib/hubRoute";
import type { HubPart } from "@shared/lib/hubRoute";
import { settingDefinitions } from "./device-preferences/registry";
import {
  settingsAreaEntry,
  settingsAreas,
  settingsAreaOrder,
  settingsPage,
  settingsRegistry,
} from "./SettingsRegistry";
import { searchSettings } from "./components/SettingsSearchResults";
import { preferencesWithoutRows } from "./settingsRouting";
import { settingsSections, type SettingsSection } from "./settingsTypes";

const hubAreas = ["agents", "storage", "git", "health"] as const;
const areas = [...settingsAreaOrder, ...hubAreas];
const blockIds = new Set(settingsRegistry.map((entry) => entry.id));

describe("settings registry", () => {
  it("gives every page blocks, adjacent and with unique ids", () => {
    expect(blockIds.size).toBe(settingsRegistry.length);
    for (const area of areas) expect(settingsAreaEntry(area)).toBeDefined();
    const order = settingsRegistry.map((entry) => entry.area);
    const seen = new Set<string>();
    order.forEach((area, index) => {
      if (index > 0 && order[index - 1] !== area) expect(seen.has(area)).toBe(false);
      seen.add(area);
    });
  });
});

describe("settings routing", () => {
  it("routes code writing and review controls to Git", () => {
    expect(settingsAreaEntry("git")?.id).toBe("source-control");
    for (const keyword of ["source control", "conventional commits", "review guides", "squash"])
      expect(searchSettings(keyword).some((item) => item.page === "source-control")).toBe(true);
  });
  it("finds what moved to the Hub, and keeps none of it here", () => {
    const moved: Record<string, HubSection | DeviceSection | "server"> = {
      simulator: "device-hub",
      xcode: "device-hub",
      "pair phone": "mobile-pairing",
      "terminal readiness": "connections",
      "remove device": "connections",
      "remote access": "access",
      "api key": "engines-channels",
      "installed engines": "engines-clis",
      "default engine": "models",
      "mcp servers": "mcp-servers",
      "connected apps": "connected-apps",
      "misty server": "server",
    };
    for (const [words, section] of Object.entries(moved))
      expect(
        searchSettings(words).filter((item) => item.page === section),
        words,
      ).toHaveLength(1);
  });
  it("puts each block of the Hub in the part its links lead to, and no page of Settings there", () => {
    for (const entry of settingsRegistry) {
      const part: HubPart | undefined = isHubSection(entry.id) ? hubSections[entry.id] : undefined;
      if (settingsAreaOrder.includes(entry.area)) expect(part, entry.id).toBeUndefined();
      else expect(part, entry.id).toBe(entry.area);
    }
  });
  it("finds what agents may do in folders under Permits", () => {
    expect(settingsPage("agents-lending")?.area).toBe("permits");
    for (const words of ["agent access", "folder grants"])
      expect(searchSettings(words).some((item) => item.page === "agents-lending")).toBe(true);
  });

  it("finds each storage provider, access, versions and backups under Storage", () => {
    expect(settingsAreaEntry("storage")?.id).toBe("files-access");
    const pages: Record<string, SettingsSection> = {
      "google drive": "files-google-drive",
      onedrive: "files-onedrive",
      dropbox: "files-dropbox",
      s3: "files-s3",
      webdav: "files-webdav",
      sftp: "files-sftp",
      "full disk access": "files-access",
      "earlier versions": "files-versions",
      "file versions": "files-versions",
      "back up": "files-backups",
    };
    for (const [words, page] of Object.entries(pages)) {
      expect(settingsPage(page)?.area, page).toBe("storage");
      expect(
        searchSettings(words).some((item) => item.page === page),
        words,
      ).toBe(true);
    }
  });
  it("keeps the versions limit in one place, under Storage", () => {
    for (const words of ["file versions", "storage limit"]) {
      const pages = searchSettings(words).map((item) => item.page);
      expect(pages.filter((page) => page.endsWith("-versions"))).toEqual(["files-versions"]);
    }
    expect(settingsSections.filter((section) => section.endsWith("-versions"))).toEqual([
      "files-versions",
    ]);
  });
  it("resolves every section id to a block that exists", () => {
    for (const section of settingsSections) expect(settingsPage(section), section).toBeDefined();
  });

  it("lands every “manage it in Settings” link on the page that holds it", () => {
    const links: Record<string, [SettingsSection, string]> = {
      "update notice": ["updates", "general"],
      "menu bar": ["menu-bar", "general"],
      "reduce motion": ["accessibility", "appearance"],
    };
    for (const [link, [section, area]] of Object.entries(links))
      expect(settingsPage(section)?.area, link).toBe(area);
  });

  it("shows every searchable preference on a page that exists", () => {
    for (const definition of settingDefinitions) {
      if (preferencesWithoutRows.has(definition.id) || isHubSection(definition.page)) continue;
      expect(settingsPage(definition.page as SettingsSection), definition.id).toBeDefined();
    }
  });
});

describe("settings titles", () => {
  it("keeps every settings page name a single word", () => {
    for (const area of Object.values(settingsAreas)) {
      expect(area.label.trim()).not.toMatch(/\s/);
    }
  });

  it("never repeats a group, page or section title anywhere in settings", async () => {
    const files = import.meta.glob(
      [
        "./sections/**/*.tsx",
        "@features/*/settings/**/*.tsx",
        "@features/agents/models/*.tsx",
        "@features/account/updater/UpdatesSection.tsx",
      ],
      { query: "?raw", import: "default", eager: true },
    ) as Record<string, string>;
    const seen = new Map<string, string>();
    const claim = (title: string, where: string) => {
      const owner = seen.get(title);
      if (owner && owner !== where) throw new Error(`"${title}" is used by ${owner} and ${where}`);
      seen.set(title, where);
    };
    for (const area of Object.values(settingsAreas)) claim(area.label, "a settings page");
    for (const entry of settingsRegistry)
      if (entry.title) claim(entry.title, `section ${entry.id}`);
    for (const [file, source] of Object.entries(files)) {
      if (file.includes(".test.")) continue;
      const titles = source.matchAll(
        /<(?:Section|SettingsSectionBlock|DesktopSettingsSection)\b[^>]*?\btitle="([^"]+)"/g,
      );
      for (const [, title] of titles) claim(title, file);
    }
  });
});
