import {
  Bell,
  Camera,
  Info,
  LockKeyhole,
  MapPin,
  Mic,
  ShieldAlert,
  type LucideIcon,
} from "lucide-react";
import { useEffect, useState } from "react";
import {
  Button,
  MenuTrigger,
  notify,
  OptionSelect,
  Popover,
  PopoverContent,
  Text,
} from "@misty/ui";
import { confirmAction } from "@/shared/lib/confirm_action";
import type { WebTab } from "./browser_tabs";
import {
  clearSiteData,
  listSiteSettings,
  setSiteSetting,
  siteName,
  type SettingValue,
  type SiteSetting,
} from "./permissions";
import { reloadPage, useLivePage } from "./web_pages";

const rows: Record<string, { label: string; icon: LucideIcon }> = {
  camera: { label: "Camera", icon: Camera },
  microphone: { label: "Microphone", icon: Mic },
  location: { label: "Location", icon: MapPin },
  notifications: { label: "Notifications", icon: Bell },
};
const choices = [
  { value: "ask", label: "Ask" },
  { value: "allow", label: "Allow" },
  { value: "block", label: "Block" },
];

function SiteSettings({ view, origin }: { view: string; origin: string }) {
  const [settings, setSettings] = useState<SiteSetting[]>([]);
  useEffect(() => {
    let current = true;
    void listSiteSettings(view).then(
      (next) => current && setSettings(next),
      () => undefined,
    );
    return () => {
      current = false;
    };
  }, [view, origin]);
  const change = (name: string, value: SettingValue) => {
    const before = settings;
    setSettings(before.map((item) => (item.name === name ? { name, value } : item)));
    void setSiteSetting(view, origin, name, value).catch(() => {
      setSettings(before);
      notify({ message: "This setting couldn't be changed.", tone: "error" });
    });
  };
  return settings.map(({ name, value }) => {
    const row = rows[name];
    if (!row) return null;
    return (
      <div key={name} className="flex items-center gap-2">
        <Text bare tone="muted" className="flex flex-none">
          <row.icon aria-hidden />
        </Text>
        <Text size="control" className="min-w-0 flex-1">
          {row.label}
        </Text>
        <OptionSelect
          aria-label={row.label}
          className="w-24"
          value={value}
          options={choices}
          onValueChange={(next) => change(name, next as SettingValue)}
        />
      </div>
    );
  });
}

async function clear(tab: string, view: string, origin: string) {
  const yes = await confirmAction(
    `This signs you out of ${siteName(origin)} and removes everything it saved on this computer.`,
    "Clear this site's data?",
  );
  if (!yes) return;
  try {
    await clearSiteData(view, origin);
    reloadPage(tab);
  } catch {
    notify({ message: "The site's data couldn't be cleared.", tone: "error" });
  }
}

/** The open site: whether its connection is encrypted, what it may use, and what it stored. */
export function SiteInfo({ tab }: { tab?: WebTab }) {
  const page = useLivePage(tab?.id ?? null);
  const [open, setOpen] = useState(false);
  const url = tab?.url ?? "";
  const web = /^https?:/i.test(url);
  const origin = web ? new URL(url).origin : url.split("/").slice(0, 3).join("/");
  const secure = url.startsWith("https:");
  const State = secure ? LockKeyhole : ShieldAlert;
  const live = page.view && !page.creating && !page.failure ? page.view : "";
  return (
    <Popover open={open} onOpenChange={setOpen}>
      <MenuTrigger
        kind="popover"
        iconOnly
        size="sm"
        icon={Info}
        label="Site information"
        disabled={!url}
      />
      <PopoverContent align="start" aria-label="Site information">
        <div className="flex flex-col gap-2">
          <Text size="control" weight="medium" className="break-all">
            {origin}
          </Text>
          {web ? (
            <Text bare tone="muted" className="flex items-center gap-2">
              <State aria-hidden />
              <Text size="control" tone="muted">
                {secure ? "Encrypted connection" : "Not secure"}
              </Text>
            </Text>
          ) : null}
          {tab && live && web ? (
            <>
              <SiteSettings key={origin} view={live} origin={origin} />
              <Button
                variant="secondary"
                className="self-start"
                onClick={() => {
                  setOpen(false);
                  void clear(tab.id, live, origin);
                }}
              >
                Clear site data
              </Button>
            </>
          ) : null}
        </div>
      </PopoverContent>
    </Popover>
  );
}
