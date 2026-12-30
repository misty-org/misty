import { useEffect } from "react";
import { useNavigate } from "react-router-dom";
import { openDevicesDialog } from "@/shared/lib/devices_dialog";

/** The page that paired a phone. A saved tab or an old link opens the Devices dialog. */
export function MobileSettingsRedirect() {
  const navigate = useNavigate();
  useEffect(() => {
    openDevicesDialog("mobile-pairing");
    void navigate("/build", { replace: true });
  }, [navigate]);
  return null;
}
