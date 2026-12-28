import { type ReactNode, useEffect, useRef } from "react";
import { createPortal } from "react-dom";

/**
 * What opens over the page: a dialog that takes the focus and gives it back, while the page
 * under it answers nothing. The keys of the Tab stay inside it, since the page is inert.
 */
export function Dialog({ label, small = false, children }: {
  label: string;
  /** A form of a few lines, which takes the room it needs and not the whole window. */
  small?: boolean;
  children: ReactNode;
}) {
  const box = useRef<HTMLDivElement>(null);
  // The page under the editor answers nothing while the editor is open, and gets the focus back after.
  useEffect(() => {
    const page = document.getElementById("app");
    const before = document.activeElement as HTMLElement | null;
    page?.setAttribute("inert", "");
    document.body.style.overflow = "hidden";
    if (!box.current?.contains(document.activeElement)) box.current?.focus();
    // A frame of the page under the dialog can take the focus by itself when it finishes to
    // load, as the viewer of draw.io does. The focus goes back to where it was in the dialog.
    let last: HTMLElement | null = null;
    const keep = (event: FocusEvent) => { last = event.target as HTMLElement; };
    const back = () => setTimeout(() => {
      const now = document.activeElement;
      if (!box.current || !now || now === document.body || box.current.contains(now)) return;
      (last && box.current.contains(last) ? last : box.current).focus();
    });
    box.current?.addEventListener("focusin", keep);
    addEventListener("blur", back);
    return () => {
      removeEventListener("blur", back);
      page?.removeAttribute("inert");
      document.body.style.overflow = "";
      before?.focus?.();
    };
  }, []);
  return createPortal(
    <div className="overlay">
      <div className={small ? "dialog small" : "dialog"} role="dialog" aria-modal="true" aria-label={label} ref={box} tabIndex={-1}>{children}</div>
    </div>,
    document.body,
  );
}
