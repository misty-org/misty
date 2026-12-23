import { AlertCircle, Download, RotateCw } from "lucide-react";
import { useState } from "react";
import { useLocation, useNavigate } from "react-router-dom";
import {
  Button,
  NavRow,
  NavRowLabel,
  Popover,
  PopoverContent,
  PopoverTrigger,
  Text,
} from "@misty/ui";
import {
  useSelfUpdate,
  selfUpdatePercent,
  checkSelfUpdate,
  isNoReleaseError,
} from "@/features/updater";
import { routes } from "@/shell/routes";

export function StatusAttention({ popoverSide = "top" }: { popoverSide?: "top" | "bottom" }) {
  const [open, setOpen] = useState(false);
  const update = useSelfUpdate();
  const navigate = useNavigate();
  const here = useLocation();
  const failure = update.phase === "failed" && !isNoReleaseError(update.error);
  const available = ["available", "downloading", "ready"].includes(update.phase);
  if (!available && !failure) return null;
  const progress = update.phase === "downloading" ? selfUpdatePercent(update) : null;
  const label = failure
    ? "Update check failed"
    : update.phase === "ready"
      ? "Update ready"
      : update.phase === "downloading"
        ? "Downloading update"
        : "Update available";
  return (
    <Popover open={open} onOpenChange={setOpen}>
      <PopoverTrigger asChild>
        <Button
          variant="secondary"
          className="tabular-nums"
          icon={failure ? AlertCircle : Download}
          aria-label={label}
        >
          {progress === null ? null : `${progress}%`}
        </Button>
      </PopoverTrigger>
      <PopoverContent align="end" side={popoverSide} size="md" kind="list">
        <div className="flex max-h-80 flex-col gap-1 overflow-y-auto">
          <Text size="control" weight="semibold" className="px-2 py-1">
            Needs attention
          </Text>
          <NavRow
            onClick={() => {
              setOpen(false);
              if (failure && !update.version) void checkSelfUpdate();
              else
                navigate(routes.update, {
                  state: { from: here.pathname + here.search + here.hash },
                });
            }}
          >
            {failure && !update.version ? <RotateCw /> : <Download />}
            <NavRowLabel className="flex-1">
              {failure && !update.version ? "Retry update check" : label}
            </NavRowLabel>
            {update.version && (
              <Text tone="muted" size="meta">
                {update.version}
              </Text>
            )}
          </NavRow>
        </div>
      </PopoverContent>
    </Popover>
  );
}
