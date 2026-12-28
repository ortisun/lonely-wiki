// The administrative rooms of the wiki, gathered behind one calm overview and one
// navigation that replaces the document tree while a person works in them.
import "./administration.css";

import { useTitle } from "./hooks.ts";
import { Icon, type IconName } from "./icons.tsx";
import { t } from "./words.ts";

interface Props {
  manage: boolean;
  pathname: string;
}

interface Destination {
  path: string;
  title: string;
  description: string;
  icon: IconName;
}

const contentDestinations = (): Destination[] => [
  {
    path: "/upkeep",
    title: t("Upkeep"),
    description: t("Find missing links, due reviews and documents that need attention."),
    icon: "upkeep",
  },
  {
    path: "/files",
    title: t("Import and export"),
    description: t("Bring documents into the wiki or take a portable copy with you."),
    icon: "files",
  },
];

const governanceDestinations = (): Destination[] => [
  {
    path: "/access",
    title: t("Access"),
    description: t("Manage people, roles and the folders they can open."),
    icon: "access",
  },
  {
    path: "/admin/features",
    title: t("Features and AI"),
    description: t("Control guest access, MCP, chat and model credentials."),
    icon: "assistant",
  },
  {
    path: "/settings",
    title: t("Settings"),
    description: t("Change the wiki name, logo and the links in its sidebar."),
    icon: "settings",
  },
];

function DestinationLink({ destination }: { destination: Destination }) {
  return (
    <a className="administration-card" href={destination.path}>
      <span className="administration-card-icon"><Icon name={destination.icon} size={20} /></span>
      <span className="administration-card-copy">
        <strong>{destination.title}</strong>
        <span>{destination.description}</span>
      </span>
      <Icon name="chevron" />
    </a>
  );
}

function DestinationGroup({ id, title, description, destinations }: {
  id: string;
  title: string;
  description: string;
  destinations: readonly Destination[];
}) {
  return (
    <section className="administration-section" aria-labelledby={id}>
      <div className="administration-section-heading">
        <h2 id={id}>{title}</h2>
        <p>{description}</p>
      </div>
      <div className="administration-cards">{destinations.map((destination) => (
        <DestinationLink destination={destination} key={destination.path} />
      ))}</div>
    </section>
  );
}

/** The overview at `/admin`: operational tools first, governance tools for managers. */
export function Administration({ manage }: Props) {
  useTitle(t("Administration"));
  return (
    <main className="screen administration-overview">
      <header className="administration-heading">
        <h1>{t("Administration")}</h1>
        <p>{t("Manage content, access and the appearance of your wiki.")}</p>
      </header>
      <DestinationGroup
        id="administration-content"
        title={t("Content and files")}
        description={t("Check your pages and manage copies of the wiki.")}
        destinations={contentDestinations()}
      />
      {manage && <DestinationGroup
        id="administration-governance"
        title={t("Access and appearance")}
        description={t("Choose who can contribute and customize the sidebar.")}
        destinations={governanceDestinations()}
      />}
    </main>
  );
}

const current = (pathname: string, destination: string): boolean =>
  pathname === destination || (destination !== "/admin" && pathname.startsWith(`${destination}/`));

function NavLink({ pathname, path, label, icon }: {
  pathname: string;
  path: string;
  label: string;
  icon: IconName;
}) {
  return (
    <a href={path} aria-current={current(pathname, path) ? "page" : undefined}>
      <Icon name={icon} /><span>{label}</span>
    </a>
  );
}

/** The focused sidebar contents used throughout the administrative routes. */
export function AdminNav({ manage, pathname }: Props) {
  return (
    <div className="administration-nav">
      <a className="administration-back" href="/">
        <Icon name="chevron" /><span>{t("Back to the wiki")}</span>
      </a>
      <div className="group" role="group" aria-labelledby="administration-nav-name">
        <p className="group-name" id="administration-nav-name">{t("Administration")}</p>
        <NavLink pathname={pathname} path="/admin" label={t("Overview")} icon="graph" />
        <NavLink pathname={pathname} path="/upkeep" label={t("Upkeep")} icon="upkeep" />
        <NavLink pathname={pathname} path="/files" label={t("Import and export")} icon="files" />
        {manage && <NavLink pathname={pathname} path="/access" label={t("Access")} icon="access" />}
        {manage && <NavLink pathname={pathname} path="/admin/features" label={t("Features and AI")} icon="assistant" />}
        {manage && <NavLink pathname={pathname} path="/settings" label={t("Settings")} icon="settings" />}
      </div>
    </div>
  );
}
