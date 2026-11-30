import { create } from "zustand";
import { notify } from "@misty/ui";
import { onFilesEvent, peopleApi, sourcesEvent, type FacePerson } from "@/features/files";
import { messageOf } from "./format";

interface PeopleStore {
  people: FacePerson[] | null;
  load(): void;
  act(work: Promise<void>, failed: string): void;
}

let following = false;

export const usePeople = create<PeopleStore>((set, get) => ({
  people: null,
  load() {
    if (!following) {
      following = true;
      onFilesEvent(sourcesEvent, () => get().load());
    }
    void peopleApi.list().then(
      (people) => set({ people }),
      () => set({ people: [] }),
    );
  },
  act(work, failed) {
    void work.then(
      () => get().load(),
      (cause) => notify({ message: messageOf(cause, failed), tone: "error" }),
    );
  },
}));

export const personName = (person: FacePerson) => person.name || "Someone";
