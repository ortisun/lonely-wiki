// A diagram is edited where it is read: its editor opens over the page, and closes back to it.
// Whoever may not propose has no such editor, and the value is null.
import { isBytes } from "@lonely-wiki/core/kinds";
import { createContext } from "react";

export interface InPlaceRequest {
  /** The diagram to edit. One that nobody wrote yet starts from the blank one of its kind. */
  path: string;
  /** Called once the diagram is published or proposed. */
  onSaved?: () => void;
}

export interface InPlace {
  /** Grows each time a diagram is saved, so that what shows it draws it again. */
  turn: number;
  open: (request: InPlaceRequest) => void;
}

export const DiagramsInPlace = createContext<InPlace | null>(null);

/** The kinds with an editor that opens over a page. An image or another file is chosen from the machine, on its own screen. */
export const editsInPlace = (kind: string): boolean => kind !== "page" && !isBytes(kind);
