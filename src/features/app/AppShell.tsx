import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { Button, Dialog, useToast } from "../../components";
import { CollectionPage } from "../browse/CollectionPage";
import { DatabaseMenu } from "../databases/DatabaseMenu";
import { DatabaseNotes } from "../databases/DatabaseNotes";
import { AccessoriesPage } from "../accessories/AccessoriesPage";
import type { AccessoryBrowseState } from "../accessories/AccessoriesPage";
import { AccessoryForm } from "../accessories/AccessoryForm";
import { AccessoryRecordPage } from "../accessories/AccessoryRecordPage";
import * as accessoriesService from "../accessories/accessoriesService";
import type { AccessoryInput } from "../accessories/types";
import { accessoryNameText } from "../mounts/recordNames";
import { captureAnchor, clearPendingAnchor, restoreAnchor } from "../browse/scrollAnchor";
import type { ScrollAnchor } from "../browse/scrollAnchor";
import { DEFAULT_SORT } from "../browse/types";
import type { BrowseState, DocumentFilter } from "../browse/types";
import { FirearmForm } from "../firearms/FirearmForm";
import { FirearmRecordPage } from "../firearms/FirearmRecordPage";
import * as firearmsService from "../firearms/firearmsService";
import type { FirearmInput } from "../firearms/types";
import { ExportDialog } from "../import-export/ExportDialog";
import { ImportDialog } from "../import-export/ImportDialog";
import { InsurancePage } from "../insurance/InsurancePage";
import { LinkedCopies } from "../linked-copies/LinkedCopies";
import { StorageLocationsPage } from "../locations/StorageLocationsPage";
import { PolicyPage } from "../insurance/PolicyPage";
import { BrandMark } from "./BrandMark";
import { firearmName, useCollection } from "./collectionStore";
import { NavigationContext } from "./navigation";
import { ThemeToggle } from "./ThemeToggle";
import { loadAppearance, saveAppearance } from "./appearance";
import { newSlideshow } from "../slideshow/session";
import { AuditProvider } from "../audit/AuditProvider";
import { AuditPage } from "../audit/AuditPage";
import { Slideshow } from "../slideshow/Slideshow";
import { resumedRecords } from "../bulkEdit/draft";
import { useSessionScope } from "../session/sessionScope";
import type { SessionScope } from "../session/sessionScope";
import type { BackTarget, Navigation, Route, ShellDialog } from "./navigation";
import "./AppShell.css";

function initialView(): BrowseState["view"] {
  return loadAppearance().browseView;
}

function initialBrowseState(): BrowseState {
  return {
    query: "",
    groupBy: undefined,
    includeDisposed: false,
    photos: "any",
    documents: "any",
    valueUpdated: "any",
    lastVerified: "any",
    storageLocation: "any",
    view: initialView(),
    sort: DEFAULT_SORT,
  };
}

/** The Accessories page starts in the layout the collection page does. */
function initialAccessoryBrowseState(): AccessoryBrowseState {
  return {
    query: "",
    groupBy: undefined,
    includeDisposed: false,
    photos: "any",
    documents: "any",
    valueUpdated: "any",
    lastVerified: "any",
    storageLocation: "any",
    view: initialView(),
    sort: DEFAULT_SORT,
  };
}

/** How far a page was scrolled, and the row of a list that was at the top of
 * the view, which says where the list was more exactly than the pixels do
 * (#109). */
interface Scrolled {
  scrollY: number;
  anchor: ScrollAnchor | null;
}

const scrolledNow = (): Scrolled => ({ scrollY: window.scrollY, anchor: captureAnchor() });

/** A page left behind by following a link, with how far it was scrolled. */
interface Visit extends Scrolled {
  route: Route;
}

/** The app frame: top bar, the current page, and the dialogs reachable
 * from anywhere (add firearm, import, export). Browse state lives here so
 * a search, grouping, or scroll position survives opening a record and
 * coming back. Following a link (a policy from a firearm, a firearm from a
 * policy) pushes onto a trail, so "back" retraces the path taken; a link to
 * a page already on the trail returns to it instead (#120). */
/** Where the form of resumed pending changes is: the firearm's or
 * accessory's record, or the policy's page, whose own dialogs then open with
 * them. A new accessory's form opens over the Accessories page. */
function resumedRoute(scope: SessionScope): Route {
  const resumed = scope.resumed?.draft;
  if (resumed?.kind === "accessory")
    return resumed.targetId != null
      ? { page: "accessory", id: resumed.targetId, from: "accessories" }
      : { page: "accessories" };
  if (resumed?.kind === "firearm" && resumed.targetId != null)
    return { page: "firearm", id: resumed.targetId, from: "collection" };
  if (resumed?.kind === "policy")
    return resumed.targetId != null
      ? { page: "policy", id: resumed.targetId }
      : { page: "insurance" };
  if (resumed?.kind === "location") return { page: "locations" };
  // A bulk edit was made on one list or the other (#496).
  const records = resumedRecords(scope);
  if (records?.length && records.every((record) => record.kind === "accessory"))
    return { page: "accessories" };
  return { page: "collection" };
}

export function AppShell() {
  const scope = useSessionScope();
  const {
    firearmsById,
    accessoriesById,
    accessories,
    accessoryKinds,
    firearms,
    policiesById,
    refresh,
  } = useCollection();
  const notify = useToast();
  // Resumed pending changes open where their form is (003 FR-039), in the session
  // that resumed them (008 research.md §6).
  const [route, setRoute] = useState<Route>(() => resumedRoute(scope));
  const [trail, setTrail] = useState<Visit[]>([]);
  const [browse, setBrowse] = useState<BrowseState>(initialBrowseState);
  const [accessoryBrowse, setAccessoryBrowse] = useState<AccessoryBrowseState>(
    initialAccessoryBrowseState,
  );
  // 024 FR-009: the Insurance page's search, kept as the lists' are.
  const [policySearch, setPolicySearch] = useState("");
  // 034 FR-011, FR-014: kept like the search, back to Any with each open.
  const [policyDocuments, setPolicyDocuments] = useState<DocumentFilter>("any");
  // 030 research.md §7: kept here, so a record opened from the slideshow
  // goes back into it. "Disposed" lasts as long as the database is open.
  const slideshow = useRef(newSlideshow());
  const [slideshowDisposed, setSlideshowDisposed] = useState(false);
  const [dialog, setDialog] = useState<ShellDialog | null>(() => {
    const resumed = scope.resumed?.draft;
    if (resumed?.mode !== "add") return null;
    if (resumed.kind === "firearm") return "addFirearm";
    return resumed.kind === "accessory" ? "addAccessory" : null;
  });
  const scrollMemory = useRef<Partial<Record<Route["page"], Scrolled>>>({});
  // Set when going back, to restore the scroll position of the page returned to.
  const restore = useRef<({ route: Route } & Scrolled) | null>(null);
  const app = useRef<HTMLDivElement>(null);

  const navigate = useCallback(
    (next: Route) => {
      scrollMemory.current[route.page] = scrolledNow();
      setTrail([]);
      setRoute(next);
    },
    [route.page],
  );

  const open = useCallback(
    (next: Route) => {
      // 030 FR-001: a new order each time. Going back doesn't come this way.
      if (next.page === "slideshow") slideshow.current = newSlideshow();
      // A link to a page already on the trail goes back to it rather than adding a step (#120).
      const index = trail.findIndex(
        (visit) =>
          visit.route.page === next.page &&
          ("id" in visit.route ? visit.route.id : null) === ("id" in next ? next.id : null),
      );
      if (index >= 0) {
        const visit = trail[index];
        restore.current = visit;
        setTrail(trail.slice(0, index));
        setRoute(visit.route);
        return;
      }
      setTrail([...trail, { route, ...scrolledNow() }]);
      setRoute(next);
    },
    [route, trail],
  );

  const back = useMemo<BackTarget | null>(() => {
    const labelFor = (target: Route): string => {
      switch (target.page) {
        case "collection":
          return "Collection";
        case "insurance":
          return "Insurance";
        case "policy":
          return policiesById.get(target.id)?.name ?? "Policy";
        case "firearm": {
          const firearm = firearmsById.get(target.id);
          return firearm ? firearmName(firearm) : "Firearm";
        }
        case "accessories":
          return "Accessories";
        case "locations":
          return "Storage locations";
        case "slideshow":
          return "Slideshow";
        case "audit":
          return "Audit";
        case "accessory": {
          // 006 FR-005: "{make} {model} · {kind}".
          const accessory = accessoriesById.get(target.id);
          return accessory
            ? accessoryNameText(accessory.make, accessory.model, accessory.kindName)
            : "Accessory";
        }
      }
    };
    const previous = trail[trail.length - 1];
    if (previous) {
      return {
        label: labelFor(previous.route),
        go: () => {
          restore.current = previous;
          setTrail((visits) => visits.slice(0, -1));
          setRoute(previous.route);
        },
      };
    }
    // The audit, reached without a trail, returns to its list (036 FR-008).
    if (route.page === "audit") {
      const list: Route = { page: route.kind === "firearm" ? "collection" : "accessories" };
      return { label: labelFor(list), go: () => navigate(list) };
    }
    // A record reached without a trail returns to the list it belongs to.
    if (route.page === "firearm") {
      // Reached through a mount, it returns to the collection.
      const list = (
        ["accessories", "collection", "insurance"].includes(route.from)
          ? { page: route.from }
          : { page: "collection" }
      ) as Route;
      return { label: labelFor(list), go: () => navigate(list) };
    }
    if (
      route.page === "accessory" &&
      ["accessories", "collection", "insurance"].includes(route.from)
    ) {
      const list = { page: route.from } as Route;
      return { label: labelFor(list), go: () => navigate(list) };
    }
    return null;
  }, [trail, route, firearmsById, accessoriesById, policiesById, navigate]);

  useLayoutEffect(() => {
    clearPendingAnchor();
    if (restore.current?.route === route) {
      const { anchor, scrollY: target } = restore.current;
      if (anchor && restoreAnchor(anchor, () => window.scrollTo(0, target))) return;
      const reached = () => window.scrollY >= target - 1;
      window.scrollTo(0, target);
      const element = app.current;
      if (reached() || !element) return;
      // A record returned to is still loading, so the page is too short to
      // reach the position yet: scroll again as it grows, until it does or the
      // user takes over (#270).
      const observer = new ResizeObserver(() => {
        window.scrollTo(0, target);
        if (reached()) stop();
      });
      const takeOver = ["wheel", "keydown", "pointerdown", "touchstart"] as const;
      const stop = () => {
        observer.disconnect();
        for (const type of takeOver) window.removeEventListener(type, stop);
      };
      observer.observe(element);
      for (const type of takeOver) window.addEventListener(type, stop);
      return stop;
    }
    // Records always open at the top; list pages return to where they were.
    const isRecord =
      route.page === "firearm" ||
      route.page === "policy" ||
      route.page === "accessory" ||
      route.page === "audit";
    const was = isRecord ? undefined : scrollMemory.current[route.page];
    if (was?.anchor && restoreAnchor(was.anchor, () => window.scrollTo(0, was.scrollY))) return;
    window.scrollTo(0, was?.scrollY ?? 0);
  }, [route]);

  useEffect(() => saveAppearance({ browseView: browse.view }), [browse.view]);

  // Ctrl/⌘+N adds a firearm from anywhere, unless a dialog is already open or
  // the slideshow is on.
  const inSlideshow = route.page === "slideshow";
  useEffect(() => {
    if (inSlideshow) return;
    function onKeyDown(event: KeyboardEvent) {
      if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "n") {
        if (document.querySelector('[role="dialog"], [role="alertdialog"]')) return;
        event.preventDefault();
        setDialog("addFirearm");
      }
    }
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [inSlideshow]);

  // Escape goes back wherever a back link shows (001 FR-040), unless it's closing a
  // dialog or popover or the user is typing in a field. The slideshow has its
  // own Escape (030 FR-014).
  useEffect(() => {
    if (inSlideshow) return;
    function onKeyDown(event: KeyboardEvent) {
      if (event.key !== "Escape" || event.defaultPrevented || !back) return;
      if (event.ctrlKey || event.metaKey || event.altKey || event.shiftKey) return;
      const target = event.target instanceof Element ? event.target : null;
      if (target?.closest("input, textarea, select, [contenteditable]")) return;
      if (
        document.querySelector(
          '[role="dialog"], [role="alertdialog"], [data-radix-popper-content-wrapper]',
        )
      )
        return;
      back.go();
    }
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [back, inSlideshow]);

  const navigation = useMemo<Navigation>(
    () => ({ route, navigate, open, back, openDialog: setDialog }),
    [route, navigate, open, back],
  );

  const activeCount = firearms.filter((f) => f.status === "active").length;
  const accessoryCount = accessories.filter((a) => a.status === "active").length;
  // Only firearms are counted: lapsing policies are called out on the
  // Insurance page itself, and mixing them in made the number keep
  // counting a policy after the firearm that prompted it was gone.
  const attentionCount = firearms.filter(
    (f) => f.status === "active" && f.insuranceWarning !== "none",
  ).length;

  async function handleCreate(input: FirearmInput, confirmedWarnings?: boolean) {
    const created = await firearmsService.createFirearm(scope, input, confirmedWarnings);
    setDialog(null);
    await refresh();
    notify(`Added ${firearmName(created)} to the collection.`);
    open({ page: "firearm", id: created.id, from: "collection" });
  }

  async function handleCreateAccessory(input: AccessoryInput) {
    const created = await accessoriesService.createAccessory(scope, input);
    setDialog(null);
    await refresh();
    const kindName = accessoryKinds.kinds.find((k) => k.id === created.accessoryKindId)?.name;
    notify(
      `Added ${accessoryNameText(created.make, created.model, kindName ?? "accessory")} to the accessories.`,
    );
    open({ page: "accessory", id: created.id, from: "accessories" });
  }

  const section =
    route.page === "firearm"
      ? route.from === "insurance"
        ? "insurance"
        : "collection"
      : route.page === "policy"
        ? "insurance"
        : route.page === "accessory"
          ? "accessories"
          : route.page === "slideshow"
            ? "collection"
            : route.page === "audit"
              ? route.kind === "firearm"
                ? "collection"
                : "accessories"
              : route.page;

  return (
    <NavigationContext.Provider value={navigation}>
      <AuditProvider>
        <div className="hd-app" ref={app}>
          {/* 030 research.md §7: in place of the frame, so nothing under the
            slideshow can take focus. */}
          {route.page === "slideshow" && (
            <Slideshow
              session={slideshow.current}
              showDisposed={slideshowDisposed}
              onShowDisposedChange={setSlideshowDisposed}
              onClose={() => (back ? back.go() : navigate({ page: "collection" }))}
              onOpenRecord={({ kind, id }) =>
                open({
                  page: kind,
                  id,
                  from: kind === "firearm" ? "collection" : "accessories",
                })
              }
            />
          )}
          <header className="hd-topbar" hidden={inSlideshow}>
            <div className="hd-topbar__inner">
              <button
                type="button"
                className="hd-brand"
                onClick={() => navigate({ page: "collection" })}
                aria-label="HoploDex — go to the collection"
              >
                <BrandMark />
                <span className="hd-brand__name hd-brand__name--wide">HoploDex</span>
              </button>

              <nav className="hd-tabs" aria-label="Sections">
                <button
                  type="button"
                  className="hd-tab"
                  aria-current={section === "collection" ? "page" : undefined}
                  onClick={() => navigate({ page: "collection" })}
                >
                  Collection
                  <span className="hd-tab__count hd-num">{activeCount}</span>
                </button>
                <button
                  type="button"
                  className="hd-tab"
                  aria-current={section === "accessories" ? "page" : undefined}
                  onClick={() => navigate({ page: "accessories" })}
                >
                  Accessories
                  <span className="hd-tab__count hd-num">{accessoryCount}</span>
                </button>
                <button
                  type="button"
                  className="hd-tab"
                  aria-current={section === "locations" ? "page" : undefined}
                  onClick={() => navigate({ page: "locations" })}
                >
                  Locations
                </button>
                <button
                  type="button"
                  className="hd-tab"
                  aria-current={section === "insurance" ? "page" : undefined}
                  onClick={() => navigate({ page: "insurance" })}
                >
                  Insurance
                  {attentionCount > 0 && (
                    <span className="hd-tab__alert hd-num">
                      <span className="hd-sr-only">, </span>
                      {attentionCount}
                      <span className="hd-sr-only"> need attention</span>
                    </span>
                  )}
                </button>
              </nav>

              <div className="hd-topbar__tools">
                <DatabaseMenu />
                {/* In a narrow window (below 75em, #382) the words hide and these are icons, so the bar
                  stays in one row at the window's minimum width (#108); the
                  title is the tooltip. */}
                <Button
                  variant="ghost"
                  size="sm"
                  icon="download"
                  className="hd-topbar__tool"
                  title="Import"
                  onClick={() => setDialog("import")}
                >
                  <span className="hd-topbar__tool-label">Import</span>
                </Button>
                <Button
                  variant="ghost"
                  size="sm"
                  icon="upload"
                  className="hd-topbar__tool"
                  title="Export"
                  onClick={() => setDialog("export")}
                >
                  <span className="hd-topbar__tool-label">Export</span>
                </Button>
                <ThemeToggle />
              </div>
            </div>
          </header>

          {/* 042 FR-019: the strip under the header, and the dialogs of linked copies. */}
          <LinkedCopies
            open={dialog === "linkedCopies"}
            onOpenChange={(open) => setDialog(open ? "linkedCopies" : null)}
          />

          <main className="hd-main" tabIndex={-1} hidden={inSlideshow}>
            {/* The database's notes head each of the three list pages and no
              record page (#59); a dismissal is kept in the session's status,
              so it hides them on all three. */}
            {(route.page === "collection" ||
              route.page === "accessories" ||
              route.page === "locations" ||
              route.page === "insurance") && <DatabaseNotes />}
            {route.page === "collection" && (
              <CollectionPage browse={browse} onBrowseChange={setBrowse} />
            )}
            {route.page === "accessories" && (
              <AccessoriesPage browse={accessoryBrowse} onBrowseChange={setAccessoryBrowse} />
            )}
            {route.page === "locations" && <StorageLocationsPage />}
            {route.page === "insurance" && (
              <InsurancePage
                search={policySearch}
                onSearchChange={setPolicySearch}
                documents={policyDocuments}
                onDocumentsChange={setPolicyDocuments}
              />
            )}
            {route.page === "policy" && <PolicyPage key={route.id} id={route.id} />}
            {route.page === "firearm" && <FirearmRecordPage key={route.id} id={route.id} />}
            {route.page === "accessory" && <AccessoryRecordPage key={route.id} id={route.id} />}
            {route.page === "audit" && <AuditPage kind={route.kind} />}
          </main>

          <Dialog
            open={dialog === "addFirearm"}
            onOpenChange={(open) => !open && setDialog(null)}
            title="Add firearm"
            description="Only the identifying details are required. Everything else can be filled in later."
            size="lg"
            bare
          >
            <FirearmForm onSubmit={handleCreate} onCancel={() => setDialog(null)} />
          </Dialog>

          <Dialog
            open={dialog === "addAccessory"}
            onOpenChange={(open) => !open && setDialog(null)}
            title="Add accessory"
            size="lg"
            bare
          >
            <AccessoryForm onSubmit={handleCreateAccessory} onCancel={() => setDialog(null)} />
          </Dialog>

          <ExportDialog
            open={dialog === "export"}
            onOpenChange={(open) => !open && setDialog(null)}
            browse={browse}
          />
          <ImportDialog
            open={dialog === "import"}
            onOpenChange={(open) => !open && setDialog(null)}
          />
        </div>
      </AuditProvider>
    </NavigationContext.Provider>
  );
}
