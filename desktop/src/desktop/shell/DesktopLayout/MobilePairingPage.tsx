import { useEffect } from "react";
import { useNavigate } from "react-router-dom";
import { hubSectionRoute } from "@/shared/lib/hub_route";

/** The page that paired a phone. A saved tab or an old link lands in the Hub. */
export function MobileSettingsRedirect() {
  const navigate = useNavigate();
  useEffect(() => {
    void navigate(hubSectionRoute("mobile-pairing"), { replace: true });
  }, [navigate]);
  return null;
}
