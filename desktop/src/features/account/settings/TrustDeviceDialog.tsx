import { useState } from "react";
import { deviceCheckCode } from "@misty/work/devices/checkCode";
import {
  Button,
  Dialog,
  DialogBody,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  FieldError,
  Surface,
  Text,
  notify,
} from "@misty-ui/desktop";
import type { AccountDeviceRow } from "@/features/account/api/accountTypes";
import { trustDevice } from "@/features/account/devices/hostRemoteControl";
import { errorText } from "@/shared/lib/format";

/**
 * Only a person who sees both screens can tell that the server names the device's real keys, so
 * this computer asks before another device may control it.
 */
export function TrustDeviceDialog(props: {
  device: AccountDeviceRow | null;
  onClose: () => void;
  onTrusted: () => void;
}) {
  const { device } = props;
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const name = device?.name || "This device";
  const close = () => {
    if (busy) return;
    setError("");
    props.onClose();
  };
  const trust = async () => {
    if (!device?.user_present_jkt) return;
    setBusy(true);
    setError("");
    try {
      await trustDevice({
        id: device.id,
        userPresentJkt: device.user_present_jkt,
        backgroundJkt: device.background_jkt ?? "",
      });
      notify({ message: `${name} may control this computer` });
      props.onTrusted();
      props.onClose();
    } catch (reason) {
      setError(errorText(reason));
    } finally {
      setBusy(false);
    }
  };
  return (
    <Dialog open={Boolean(device)} onOpenChange={(open) => !open && close()}>
      <DialogContent size="sm">
        <DialogHeader>
          <DialogTitle>{`Let ${name} control this computer?`}</DialogTitle>
          <DialogDescription>
            Allow it only if {name} shows this same check code. On a computer it&apos;s in Hub,
            under Devices. On a phone it&apos;s in Settings, under Security.
          </DialogDescription>
        </DialogHeader>
        <DialogBody className="grid gap-4">
          <Surface tone="well" radius="lg" className="p-3 text-center">
            <Text size="title" weight="semibold" tone="bright" className="tracking-wider">
              {deviceCheckCode(device?.user_present_jkt ?? "", device?.background_jkt)}
            </Text>
          </Surface>
          <FieldError message={error} />
        </DialogBody>
        <DialogFooter>
          <Button variant="quiet" disabled={busy} onClick={close}>
            Cancel
          </Button>
          <Button variant="primary" disabled={busy} onClick={() => void trust()}>
            Codes match
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
