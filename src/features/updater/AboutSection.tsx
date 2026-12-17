// Adapted from T3 Code's AboutSettingsPanel and OpenSourceLicenses (3230a8a3).
// Copyright (c) 2026 T3 Tools Inc. MIT, see NOTICE.
import { useEffect, useLayoutEffect, useState } from "react";
import { Button, OpenSourceLicenses, Text, type ThirdPartyLicenseManifest } from "@misty/ui";
import { setBrowserWebviewsSuspended } from "@/features/app-windows";
import { DesktopSettingsRow } from "@/features/settings/desktop";
import { mistyPublicPage } from "@/shared/platform/misty_public_url";
import { openSystemExternalLink } from "@/shared/platform/open_external_link";
import { loadLicenseManifest } from "./api/license_manifest";

export function AboutSection() {
  const [error, setError] = useState(false);
  const version = import.meta.env.MISTY_APP_VERSION;
  const links = [
    ["Privacy policy", mistyPublicPage("/privacy")],
    ["Terms", mistyPublicPage("/terms")],
  ] as const;
  function visit(href: string) {
    setError(false);
    void openSystemExternalLink(href).catch(() => setError(true));
  }
  return (
    <>
      <DesktopSettingsRow
        label="Misty"
        description={version ? "Desktop version " + version : "Desktop build"}
      >
        <Button variant="secondary" onClick={() => visit("https://github.com/misty-org/misty")}>
          View source
        </Button>
      </DesktopSettingsRow>
      {links.map(
        ([label, href]) =>
          href && (
            <DesktopSettingsRow key={label} label={label}>
              <Button
                variant="secondary"
                aria-label={"View " + label.toLowerCase()}
                onClick={() => visit(href)}
              >
                View
              </Button>
            </DesktopSettingsRow>
          ),
      )}
      {error && (
        <Text role="alert" tone="danger" size="meta">
          Could not open this link.
        </Text>
      )}
    </>
  );
}

function LicenseViewer({ onClose }: { onClose: () => void }) {
  const [request, setRequest] = useState(0);
  const [manifest, setManifest] = useState<ThirdPartyLicenseManifest>();
  const [error, setError] = useState<string>();
  useLayoutEffect(() => {
    setBrowserWebviewsSuspended(true, "open-source-licenses");
    return () => setBrowserWebviewsSuspended(false, "open-source-licenses");
  }, []);
  useEffect(() => {
    const controller = new AbortController();
    const timer = window.setTimeout(() => controller.abort(), 30_000);
    let current = true;
    void loadLicenseManifest(controller.signal)
      .then(
        (value) => {
          if (current) setManifest(value);
        },
        () => {
          if (current) setError("Could not read the bundled notices.");
        },
      )
      .finally(() => window.clearTimeout(timer));
    return () => {
      current = false;
      window.clearTimeout(timer);
      controller.abort();
    };
  }, [request]);
  return (
    <OpenSourceLicenses
      entries={manifest?.entries}
      error={error}
      onClose={onClose}
      onRetry={() => {
        setError(undefined);
        setRequest((i) => i + 1);
      }}
      onSource={(url) =>
        void openSystemExternalLink(url).catch(() => setError("Could not open the project link."))
      }
    />
  );
}

export function LicensesSection() {
  const [open, setOpen] = useState(false);
  return (
    <>
      <DesktopSettingsRow
        label="Third-party notices"
        description="Browse licenses for Misty, its desktop packages and bundled tools."
      >
        <Button variant="secondary" onClick={() => setOpen(true)}>
          View licenses
        </Button>
      </DesktopSettingsRow>
      {open && <LicenseViewer onClose={() => setOpen(false)} />}
    </>
  );
}
