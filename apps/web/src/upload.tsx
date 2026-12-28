import { type DragEvent, useRef, useState } from "react";

import { Icon } from "./icons.tsx";
import { t } from "./words.ts";

interface Props {
  label: string;
  accept?: string;
  hint: string;
  disabled: boolean;
  folder?: boolean;
  onFiles: (files: File[]) => void;
  onFolder?: (entry: FileSystemDirectoryEntry | null) => void;
}

/** The button and the drop area lead to the same preview. The native picker also works without drag. */
export function Upload({ label, accept, hint, disabled, folder, onFiles, onFolder }: Props) {
  const input = useRef<HTMLInputElement>(null);
  const [over, hover] = useState(false);
  const drop = (event: DragEvent) => {
    event.preventDefault();
    hover(false);
    if (disabled) return;
    const transfer = event.dataTransfer;
    if (!folder) return onFiles([...transfer.files]);
    const entry = transfer.items.length === 1 && transfer.items[0]?.webkitGetAsEntry?.();
    onFolder?.(entry && entry.isDirectory ? entry as FileSystemDirectoryEntry : null);
  };
  return <div className="upload">
    <input ref={input} type="file" hidden aria-label={label} accept={accept} disabled={disabled}
      {...(folder ? { multiple: true, webkitdirectory: "" } : {})}
      onChange={(event) => {
        const files = [...(event.target.files ?? [])];
        if (files.length) onFiles(files);
        event.target.value = "";
      }} />
    <button className="drop-area" type="button" disabled={disabled} data-over={over}
      onClick={() => input.current?.click()} onDragOver={(event) => { event.preventDefault(); hover(!disabled); }}
      onDragLeave={() => hover(false)} onDrop={drop}>
      <span className="drop-symbol"><Icon name={folder ? "folder" : "upload"} size={26} /></span>
      <strong>{folder ? t("Drop a folder here") : t("Drop a file here")}</strong>
      <span className="quiet">{hint}</span>
      <span className="browse">{folder ? t("Choose a folder…") : t("Choose a file")}</span>
    </button>
  </div>;
}
