import { useEffect, useRef, useState } from "react";
import { useLocation, useNavigate } from "react-router-dom";
import { routes } from "@/app/shell/routes";
import { useAuth } from "@/features/account";
import { reserveMistyUpdate } from "@/features/app-windows";
import { useAppUpdateRequired } from "@/api/client/app_version";
import { Button, Progress, StepPage, Text } from "@misty/ui";
import { readableUpdateError } from "./update_progress";
import {
  downloadSelfUpdate,
  followSelfUpdate,
  installSelfUpdate,
  selfUpdatePercent,
  useSelfUpdate,
} from "./self_update";

export function UpdatePage() {
  const update = useSelfUpdate();
  const required = useAppUpdateRequired((state) => state.minimum);
  const { user } = useAuth();
  const navigate = useNavigate();
  const location = useLocation();
  const from = (location.state as { from?: string } | null)?.from;
  const [error, setError] = useState("");
  const installing = useRef(false);

  useEffect(() => {
    followSelfUpdate();
    void downloadSelfUpdate().catch(() => undefined);
  }, []);

  const install = () => {
    if (installing.current) return;
    installing.current = true;
    let release = () => {};
    try {
      release = reserveMistyUpdate();
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : String(cause));
      installing.current = false;
      return;
    }
    void installSelfUpdate()
      .catch((cause: unknown) => {
        setError(readableUpdateError(cause));
        installing.current = false;
      })
      .finally(release);
  };

  useEffect(() => {
    if (update.phase === "ready") install();
  }, [update.phase]);

  const leave = () => navigate(from ?? (user ? routes.agents : routes.signIn), { replace: true });
  const retry = () => {
    setError("");
    if (update.phase === "ready") {
      install();
      return;
    }
    void downloadSelfUpdate().catch(() => undefined);
  };

  const failed = error || (update.phase === "failed" ? readableUpdateError(update.error) : "");
  const upToDate = update.phase === "current" && required === null;
  const percent = selfUpdatePercent(update);
  const title = upToDate
    ? "Misty is up to date"
    : update.version
      ? `Updating to Misty ${update.version}`
      : "Updating Misty";
  return (
    <StepPage
      label="Update steps"
      steps={2}
      current={update.phase === "ready" ? 1 : 0}
      title={title}
      actions={
        upToDate ? (
          <Button variant="primary" onClick={leave}>
            Continue
          </Button>
        ) : failed ? (
          <>
            {required === null ? (
              <Button variant="quiet" onClick={leave}>
                Not now
              </Button>
            ) : null}
            <Button variant="primary" onClick={retry}>
              Try again
            </Button>
          </>
        ) : null
      }
    >
      {required !== null && !upToDate ? (
        <Text wrap tone="muted">
          {required
            ? `This server needs Misty ${required} or later.`
            : "This server needs a newer version of Misty."}
        </Text>
      ) : null}
      {upToDate ? null : failed ? (
        <Text wrap tone="danger">
          {failed}
        </Text>
      ) : (
        <Progress
          aria-label="Update progress"
          value={update.phase === "ready" ? 100 : (percent ?? undefined)}
        />
      )}
    </StepPage>
  );
}
