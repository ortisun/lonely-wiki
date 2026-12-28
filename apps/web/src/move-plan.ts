import { extensionOf, folderOf } from "@lonely-wiki/core/kinds";
import { fold } from "@lonely-wiki/core/links";
import { checkPath } from "@lonely-wiki/core/paths";

import type { ChangeEdit, Edit, EditReport } from "./api.ts";

export interface Move { path: string; new_path: string; base_revision: number }
export interface Plan {
  edits: (Edit & { before?: string })[];
  reports: EditReport[];
  may_publish: boolean;
  move_revision: number;
}

export function inFolder(path: string, folder: string): string {
  return (folder ? folder + "/" : "") + path.slice(path.lastIndexOf("/") + 1);
}

/** Include the parents of folders whose only documents are nested several levels down. */
export function foldersOf(documents: readonly { path: string }[]): string[] {
  const folders = new Set<string>();
  for (const doc of documents) {
    let folder = folderOf(doc.path);
    while (folder && !folders.has(folder)) {
      folders.add(folder);
      folder = folderOf(folder);
    }
  }
  return [...folders].sort((a, b) => a.localeCompare(b));
}

export function destination({path, new_path}: Move): "same" | "format" | "invalid" | null {
  const checked = checkPath(new_path);
  if ("problem" in checked) return "invalid";
  if (fold(checked.path) === fold(path)) return "same";
  return extensionOf(checked.path) === extensionOf(path) ? null : "format";
}

export function normalized(move: Move): Move {
  const checked = checkPath(move.new_path);
  return "path" in checked ? { ...move, new_path: checked.path } : move;
}

export function blocked(plan: Plan): boolean {
  return !Number.isInteger(plan.move_revision) || !plan.edits.length || plan.reports.length !== plan.edits.length ||
    plan.reports.some((report) => report.conflict || report.problems.length || report.merged);
}

/** Only the reviewed write operations can be sent. Old versions belong to the diff alone. */
export function writes(plan: Plan): Edit[] {
  return plan.edits.map(({ path, new_path, content, base_revision }) => ({
    action: "write", path, new_path: new_path ?? undefined, content: content ?? undefined, base_revision,
  }));
}

/** An approval may publish only what the reviewer saw, including every required backlink. */
export function coversReferences(plan: Plan, proposal: readonly Pick<ChangeEdit, "path" | "new_path" | "after" | "base_revision_id">[]): boolean {
  return !blocked(plan) && plan.edits.every((edit) => proposal.some((one) =>
    one.path === edit.path && one.new_path === (edit.new_path ?? null) && one.base_revision_id === edit.base_revision &&
    (edit.content === undefined || one.after === edit.content)));
}
