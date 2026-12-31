import {
  AlertDialog,
  AlertDialogAction,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
  Text,
} from "@misty-ui/desktop";
import type { SftpServerKey } from "@/features/file-access";

export function SftpTrustDialog({
  server,
  onTrust,
  onCancel,
}: {
  server: SftpServerKey | null;
  onTrust(server: SftpServerKey): void;
  onCancel(): void;
}) {
  const place = server && server.port !== 22 ? `${server.host}:${server.port}` : server?.host;
  return (
    <AlertDialog open={server !== null} onOpenChange={(open) => (open ? undefined : onCancel())}>
      <AlertDialogContent>
        <AlertDialogHeader>
          <AlertDialogTitle>Trust {place}?</AlertDialogTitle>
          <AlertDialogDescription>
            This computer hasn't connected to this server before. Trust it only if this fingerprint
            matches the one whoever runs the server gives you.
          </AlertDialogDescription>
        </AlertDialogHeader>
        {server ? (
          <div className="grid gap-1">
            <Text size="meta" tone="muted">
              {server.algorithm}
            </Text>
            <Text size="control" tone="bright" wrap>
              {server.fingerprint}
            </Text>
          </div>
        ) : null}
        <AlertDialogFooter>
          <AlertDialogCancel onClick={onCancel}>Cancel</AlertDialogCancel>
          <AlertDialogAction onClick={() => server && onTrust(server)}>Trust</AlertDialogAction>
        </AlertDialogFooter>
      </AlertDialogContent>
    </AlertDialog>
  );
}
