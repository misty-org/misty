import { getVersion } from "@tauri-apps/api/app";
import { useEffect, useState } from "react";
import { useNavigate } from "react-router-dom";

import { routes } from "@app/shell/routes";
import { DesktopSettingsRow } from "@features/settings/desktop";
import { SystemErrorNotice } from "@shared/platform/systemErrors";
import { hasTauriInternals } from "@shared/platform/tauri";
import { Button } from "@misty-ui/desktop";
import { onUpdateCheckRequest } from "./updateCheckRequest";
import { isNoReleaseError, readableUpdateError } from "./updateProgress";
import {
  checkSelfUpdate,
  followSelfUpdate,
  useSelfUpdate,
  type SelfUpdateState,
} from "./selfUpdate";

function statusOf(update: SelfUpdateState): string {
  switch (update.phase) {
    case "checking":
      return "";
    case "current":
      return "You’re up to date";
    case "available":
    case "downloading":
    case "ready":
      return `Version ${update.version ?? ""} is available`;
    case "failed":
      if (isNoReleaseError(update.error)) return "No release has been published yet";
      return update.version ? `Version ${update.version} couldn't update` : "The last check failed";
    default:
      return "Not checked";
  }
}

export function DesktopUpdaterSettings() {
  const update = useSelfUpdate();
  const navigate = useNavigate();
  const [version, setVersion] = useState("0.1.0");
  const supported = hasTauriInternals();

  useEffect(() => {
    followSelfUpdate();
    return onUpdateCheckRequest(() => void checkSelfUpdate(true));
  }, []);

  useEffect(() => {
    if (!supported) return;
    void getVersion()
      .then(setVersion)
      .catch(() => undefined);
  }, [supported]);

  const failure =
    update.phase === "failed" && !isNoReleaseError(update.error)
      ? readableUpdateError(update.error)
      : "";
  const status = supported ? statusOf(update) : "Updates come with packaged builds";
  const found =
    update.phase !== "current" && update.phase !== "checking" && Boolean(update.version);

  return (
    <DesktopSettingsRow
      label="Version"
      description={
        status ? `${version}, ${status.charAt(0).toLowerCase()}${status.slice(1)}` : version
      }
    >
      <div className="flex min-w-0 items-center justify-end gap-2">
        {failure ? (
          <SystemErrorNotice
            error={failure}
            scope="settings:updates"
            title="Misty update needs attention"
          />
        ) : null}
        {found ? (
          <Button
            type="button"
            widthOf={["Update", "Check now"]}
            onClick={() => navigate(routes.update, { state: { from: routes.build } })}
          >
            Update
          </Button>
        ) : (
          <Button
            type="button"
            variant="secondary"
            widthOf={["Update", "Check now"]}
            disabled={!supported || update.phase === "checking"}
            onClick={() => void checkSelfUpdate(true)}
          >
            Check now
          </Button>
        )}
      </div>
    </DesktopSettingsRow>
  );
}
