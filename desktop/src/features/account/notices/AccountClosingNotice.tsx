import { useState } from "react";
import { accountAPI } from "@/features/account/api/api";
import { accountClosingMessage, useAccountClosing } from "@/api/client/accountLimits";
import { useNotice } from "@misty-ui/desktop";
import { AccountExportDialog } from "@/features/account/export/AccountExportDialog";
import { useAuth } from "@/features/account/sessions/authState";

export function AccountClosingNotice() {
  const deleteAt = useAccountClosing((state) => state.deleteAt);
  const { user } = useAuth();
  const [dismissed, setDismissed] = useState<string | null>(null);
  const [exporting, setExporting] = useState(false);
  const [google, setGoogle] = useState(false);
  const openExport = () => {
    setExporting(true);
    void accountAPI
      .me()
      .then((me) => setGoogle(me.provider === "google"))
      .catch(() => undefined);
  };
  useNotice(Boolean(deleteAt && user) && dismissed !== deleteAt, {
    message: deleteAt ? accountClosingMessage(deleteAt) : "",
    action: { label: "Export", onSelect: openExport },
    onDismiss: () => setDismissed(deleteAt),
  });
  if (!deleteAt || !user) return null;
  return (
    <>
      <AccountExportDialog
        open={exporting}
        onOpenChange={setExporting}
        email={user.email}
        google={google}
      />
    </>
  );
}
