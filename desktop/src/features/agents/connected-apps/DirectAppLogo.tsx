import { useEffect, useState } from "react";
import { AppLogoImage, Mark, markFor } from "@misty/ui";
import { directAppsAPI } from "./direct_api";

const logos = new Map<string, string | null>();
const waiting = new Map<string, Promise<string | null>>();

function logoOf(url: string): Promise<string | null> {
  const known = logos.get(url);
  if (known !== undefined) return Promise.resolve(known);
  let pending = waiting.get(url);
  if (!pending) {
    pending = directAppsAPI
      .icon(url)
      .catch(() => null)
      .then((found) => {
        logos.set(url, found);
        waiting.delete(url);
        return found;
      });
    waiting.set(url, pending);
  }
  return pending;
}

export function DirectAppLogo({
  app,
  name,
  icon,
  size,
}: {
  app: string;
  name: string;
  icon?: string;
  size?: number;
}) {
  const brand = Boolean(markFor(app));
  const [loaded, setLoaded] = useState<{ icon: string; src: string | null }>();
  useEffect(() => {
    if (brand || !icon) return;
    let live = true;
    void logoOf(icon).then((src) => live && setLoaded({ icon, src }));
    return () => {
      live = false;
    };
  }, [brand, icon]);
  if (brand) return <Mark of={app} size={size} />;
  const src = icon && (loaded?.icon === icon ? loaded.src : logos.get(icon));
  return <AppLogoImage src={src || undefined} name={name || app} size={size ?? "glyph"} />;
}
