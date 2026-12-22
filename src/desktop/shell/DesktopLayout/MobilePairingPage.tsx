import { useEffect } from "react";
import { useNavigate } from "react-router-dom";
import { openSettings } from "@/features/settings";
import { globalPagePath } from "./shell_modes";

export function MobileSettingsRedirect() {
  const navigate = useNavigate();
  useEffect(() => {
    openSettings("mobile-pairing");
    navigate(globalPagePath("workbench"), { replace: true });
  }, [navigate]);
  return null;
}
