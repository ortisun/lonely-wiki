import type { Kind } from "@lonely-wiki/core/kinds";
import { Suspense, lazy } from "react";

import { t } from "../words.ts";

export interface EditProps {
  /** The content when the editor opens. Later values are ignored: the editor holds its own. */
  content: string;
  onChange: (content: string) => void;
}

const EDITORS: Partial<Record<Kind, ReturnType<typeof lazy<React.ComponentType<EditProps>>>>> = {
  excalidraw: lazy(() => import("./excalidraw-edit.tsx")),
  bpmn: lazy(() => import("./bpmn-edit.tsx")),
  drawio: lazy(() => import("./drawio.tsx").then((module) => ({ default: module.DrawioEdit }))),
};

export const hasCanvas = (kind: Kind): boolean => kind in EDITORS;

export function DiagramEdit({ kind, ...props }: EditProps & { kind: Kind }) {
  const Editor = EDITORS[kind];
  return Editor ? <Suspense fallback={<p className="quiet diagram-wait">{t("Loading the editor…")}</p>}><Editor {...props} /></Suspense> : null;
}
