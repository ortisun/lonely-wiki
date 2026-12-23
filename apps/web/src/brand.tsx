// Whose wiki this is: the name and the logo that its owner chose, in the sidebar and on the
// sign-in page. Without a name it is lonely-wiki, and without a logo it carries the mark.
import { useState } from "react";

import { PRODUCT } from "./hooks.ts";
import { Mark } from "./icons.tsx";

export function Brand({ name, logo, size = 22 }: { name: string; logo: string | null; size?: number }) {
  // An image that does not load, such as one whose folder was just closed, leaves the mark.
  const [failed, setFailed] = useState("");
  return (
    <>
      {/* The name beside it says whose wiki this is, so the image says nothing more to a screen reader. */}
      {logo && failed !== logo ? <img className="logo" src={logo} alt="" onError={() => setFailed(logo)} /> : <Mark size={size} />}
      <span className="brand-name">{name || PRODUCT}</span>
    </>
  );
}
