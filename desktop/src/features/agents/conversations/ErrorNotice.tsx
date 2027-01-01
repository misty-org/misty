import { useNotice } from "@misty-ui/desktop";

export function ErrorNotice({
  message,
  onDismiss,
}: {
  message: string | null | undefined;
  onDismiss?: () => void;
}) {
  useNotice(Boolean(message), { message: message ?? "", tone: "error", onDismiss });
  return null;
}
