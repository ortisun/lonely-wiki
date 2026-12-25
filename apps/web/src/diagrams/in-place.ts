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

/** A diagram written in the text of a page, in a block named by its kind. */
export interface BlockRequest {
  /** The page that holds the diagram. */
  page: string;
  /** The version of the page that the reader has, and its text. */
  revision: number;
  text: string;
  /** Which diagram of the page it is, as `diagramBlocks` counts them. */
  index: number;
  /** Whether the reader publishes the page, or only proposes a change of it. */
  mayPublish: boolean;
}

export interface InPlace {
  /** Grows each time a diagram is saved, so that what shows it draws it again. */
  turn: number;
  open: (request: InPlaceRequest) => void;
  /** Open the editor of a diagram of a page over the page. Saving it changes the page. */
  openBlock: (request: BlockRequest) => void;
}

export const DiagramsInPlace = createContext<InPlace | null>(null);

/** The kinds with an editor that opens over a page. An image or another file is chosen from the machine, on its own screen. */
export const editsInPlace = (kind: string): boolean => kind !== "page" && !isBytes(kind);
