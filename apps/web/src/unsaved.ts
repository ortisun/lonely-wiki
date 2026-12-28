const listeners = new Set<() => void>();
let unsaved = false;

export const hasUnsaved = (): boolean => unsaved;

/** Keep every open surface in sync with whether navigation would discard work. */
export function setUnsaved(value: boolean): void {
  if (value === unsaved) return;
  unsaved = value;
  for (const listener of listeners) listener();
}

export function listenUnsaved(listener: () => void): () => void {
  listeners.add(listener);
  return () => void listeners.delete(listener);
}
