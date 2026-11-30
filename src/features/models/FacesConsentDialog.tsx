import { useState } from "react";
import { create } from "zustand";
import {
  Button,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  NumberedList,
  notify,
} from "@misty/ui";
import { useModelStore } from "./models_store";

const useFacesConsent = create<{ asking: string | null }>(() => ({ asking: null }));

export function askToFindFaces(id: string) {
  useFacesConsent.setState({ asking: id });
}

const points = [
  "Misty finds the faces in the pictures of your places and groups the same face into one person, which you can name.",
  "It all happens on this computer. Faces and what they look like are never sent anywhere, synced or backed up to your Spaces.",
  "Only turn this on for pictures of people who are fine with it.",
  "Delete face data in Settings › Files removes every face and person, and turns this off.",
];

export function FacesConsentDialog() {
  const asking = useFacesConsent((state) => state.asking);
  const [busy, setBusy] = useState(false);
  const close = () => useFacesConsent.setState({ asking: null });

  const turnOn = async () => {
    if (!asking) return;
    setBusy(true);
    try {
      await useModelStore.getState().use("faces", asking);
      close();
    } catch {
      notify({ message: "Finding faces couldn't be turned on. Try again.", tone: "error" });
    } finally {
      setBusy(false);
    }
  };

  return (
    <Dialog open={asking !== null} onOpenChange={(open) => !open && !busy && close()}>
      <DialogContent size="md">
        <DialogHeader>
          <DialogTitle>Find faces in your pictures?</DialogTitle>
        </DialogHeader>
        <DialogBody>
          <NumberedList items={points} />
        </DialogBody>
        <DialogFooter>
          <Button variant="quiet" size="lg" disabled={busy} onClick={close}>
            Cancel
          </Button>
          <Button variant="primary" size="lg" disabled={busy} onClick={() => void turnOn()}>
            Turn on
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
