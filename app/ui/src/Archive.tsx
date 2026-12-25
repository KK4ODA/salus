import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { call, Fault, type Dashboard as Overview, type Imported, type PickedFile, type Settings, type State } from "./api";
import { useGarmin } from "./garmin";
import { Mark, ShellContext, type Where } from "./parts";
import { Backups } from "./pages/Backups";
import { Dashboard } from "./pages/Dashboard";
import { Garmin } from "./pages/Garmin";
import { Inbox } from "./pages/Inbox";
import { Library } from "./pages/Library";
import { People } from "./pages/People";
import { Privacy } from "./pages/Privacy";
import { Trends } from "./pages/Trends";
import { UpdatePage } from "./pages/Update";
import { Updates } from "./pages/Updates";
import { Visits } from "./pages/Visits";
import { Palette } from "./Palette";
import { explain, many } from "./words";

const places: [string, [Where["page"], string][]][] = [
  ["Overview", [["dashboard", "Dashboard"], ["inbox", "Inbox"]]],
  ["Records", [["library", "Document library"], ["visits", "Visits"]]],
  ["Healthcare", [["people", "Care team"], ["updates", "Care coordination"]]],
  ["Wearable", [["trends", "Health trends"], ["garmin", "Garmin"]]],
  ["System", [["archive", "Backup and archive"], ["privacy", "Privacy and security"]]],
];
/** Alt 1 to 9, then Alt 0. */
const order = places.flatMap(([, all]) => all.map(([page]) => page));
const placeOf = (key: string) => (/^[0-9]$/.test(key) ? order[(Number(key) + 9) % 10] : undefined);

export function Archive({ state, onLock }: { state: State; onLock(): void }) {
  const [where, setWhere] = useState<Where>({ page: "dashboard" });
  const [change, setChange] = useState(0);
  const [toast, setToast] = useState("");
  const [importing, setImporting] = useState<string | null>(null);
  const [working, setWorking] = useState("");
  const [finding, setFinding] = useState(false);
  const [narrow, setNarrow] = useState(false);
  const [waiting, setWaiting] = useState(0);
  const main = useRef<HTMLElement>(null);
  const busy = useRef(false);

  const tell = useCallback((text: string) => setToast(text), []);
  useEffect(() => {
    if (!toast) return;
    const timer = setTimeout(() => setToast(""), 3000 + 50 * toast.length);
    return () => clearTimeout(timer);
  }, [toast]);
  const fail = useCallback(
    (e: unknown) => {
      if (e instanceof Fault && e.code === "locked") onLock();
      else tell(explain(e));
    },
    [onLock, tell],
  );
  const changed = useCallback(() => setChange((n) => n + 1), []);
  const go = useCallback((to: Where) => {
    setWhere(to);
    main.current?.focus();
  }, []);

  const { readExport, fetchNow, fetchQuietly } = useGarmin({ tell, fail, changed, setWorking });

  const bring = useCallback(
    async (files: PickedFile[], fromFolder: boolean) => {
      let added = 0;
      let same = 0;
      const refused: string[] = [];
      for (const [i, file] of files.entries()) {
        setImporting(`Reading ${i + 1} of ${files.length}`);
        try {
          const { result } = await call<Imported>("import", { file, from_folder: fromFolder });
          if (result === "new") added++;
          else same++;
        } catch (e) {
          if (e instanceof Fault && e.code === "locked") throw e;
          refused.push(`${file.name}: ${explain(e)}`);
        }
        if (i % 10 === 9) changed();
      }
      changed();
      const parts = [
        added && `${many(added, "document")} added to the inbox.`,
        same && `${many(same, "file")} already here.`,
        refused.length > 0 && (refused.length === 1 ? refused[0] : `${refused.length} files not imported. ${refused[0]}`),
      ];
      tell(parts.filter(Boolean).join(" "));
      return added;
    },
    [changed, tell],
  );

  const importFiles = useCallback(async () => {
    if (busy.current) return tell("Salus is still working. Try again in a moment.");
    busy.current = true;
    try {
      const added = await bring(await call<PickedFile[]>("pick_documents"), false);
      if (added) go({ page: "inbox" });
    } catch (e) {
      fail(e);
    } finally {
      busy.current = false;
      setImporting(null);
    }
  }, [bring, fail, go, tell]);

  // Looks for work of its own: new files in the import folder, a daily backup.
  useEffect(() => {
    const look = async () => {
      if (busy.current) return;
      busy.current = true;
      try {
        const due = await call<{ backup: boolean; vault: boolean; import: boolean; garmin: boolean }>("due");
        if (due.import) {
          const files = await call<PickedFile[]>("scan_import_folder");
          if (files.length) await bring(files, true);
          setImporting(null);
        }
        if (due.backup) {
          setWorking("Making a backup");
          await call("backup", { place: "backup" });
          changed();
        }
        if (due.vault) {
          setWorking("Updating the vault");
          await call("fill_vault");
          changed();
        }
        if (due.garmin) {
          // Files of the person can go first while Garmin answers.
          busy.current = false;
          setWorking("");
          await fetchQuietly();
        }
      } catch (e) {
        fail(e);
      } finally {
        busy.current = false;
        setImporting(null);
        setWorking("");
      }
    };
    void look();
    const timer = setInterval(look, 2 * 60_000);
    return () => clearInterval(timer);
  }, [bring, changed, fail, fetchQuietly]);

  // Tells the core that someone is here, at most every 15 seconds.
  useEffect(() => {
    let last = 0;
    const touch = () => {
      if (Date.now() - last < 15_000) return;
      last = Date.now();
      call("touch").catch(() => {});
    };
    const kinds = ["pointerdown", "pointermove", "keydown", "wheel"];
    kinds.forEach((k) => addEventListener(k, touch, { passive: true }));
    return () => kinds.forEach((k) => removeEventListener(k, touch));
  }, []);

  useEffect(() => {
    call<Overview>("dashboard").then((d) => setWaiting(d.inbox), fail);
    call<Settings>("settings").then((s) => {
      if (s.theme === "system") delete document.documentElement.dataset.theme;
      else document.documentElement.dataset.theme = s.theme;
    }, fail);
  }, [change, fail]);
  useEffect(() => () => void delete document.documentElement.dataset.theme, []);

  const lock = useCallback(() => void call("lock").then(onLock, onLock), [onLock]);
  useEffect(() => {
    const press = (e: KeyboardEvent) => {
      const key = e.key.toLowerCase();
      const ctrl = (e.ctrlKey || e.metaKey) && !e.altKey && !e.shiftKey;
      if (ctrl && key === "k") setFinding(true);
      else if (ctrl && key === "l") lock();
      else if (ctrl && key === "i") void importFiles();
      else if (ctrl && key === "b") setNarrow((n) => !n);
      else if (e.altKey && !e.ctrlKey && placeOf(e.key)) go({ page: placeOf(e.key) } as Where);
      else return;
      e.preventDefault();
    };
    addEventListener("keydown", press);
    return () => removeEventListener("keydown", press);
  }, [go, importFiles, lock]);

  const shell = useMemo(
    () => ({ go, tell, fail, change, changed, importFiles, importing, garmin: { readExport, fetchNow } }),
    [go, tell, fail, change, changed, importFiles, importing, readExport, fetchNow],
  );
  const page = () => {
    switch (where.page) {
      case "dashboard":
        return <Dashboard />;
      case "inbox":
        return <Inbox id={where.id} />;
      case "library":
        return <Library key={`${where.find}/${where.year}/${where.id}`} id={where.id} at={where.at} find={where.find} year={where.year} />;
      case "visits":
        return <Visits id={where.id} />;
      case "people":
        return <People id={where.id} />;
      case "updates":
        return where.id ? <UpdatePage key={where.id} id={where.id} /> : <Updates />;
      case "trends":
        return <Trends />;
      case "garmin":
        return <Garmin />;
      case "archive":
        return <Backups />;
      case "privacy":
        return <Privacy state={state} />;
    }
  };

  return (
    <ShellContext value={shell}>
      <div className={narrow ? "app narrow" : "app"}>
        <nav aria-label="Main">
          <div className="brand">
            <Mark size={26} />
            <span>Salus</span>
          </div>
          {places.map(([group, all]) => (
            <section key={group}>
              <h2>{group}</h2>
              {all.map(([page, name]) => (
                <button
                  key={page}
                  aria-current={where.page === page ? "page" : undefined}
                  title={`Alt ${(order.indexOf(page) + 1) % 10}`}
                  onClick={() => go({ page } as Where)}
                >
                  {name}
                  {page === "inbox" && waiting > 0 && <i aria-label={`${waiting} waiting`}>{waiting}</i>}
                </button>
              ))}
            </section>
          ))}
        </nav>
        <div className="body">
          <header>
            <button className="fold" aria-label="Show or hide the menu" title="Ctrl B" onClick={() => setNarrow(!narrow)}>
              <svg width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.4" aria-hidden="true">
                <rect x="1.700" y="2.500" width="12.600" height="11" rx="1.500" />
                <path d="M6 2.500v11" />
              </svg>
            </button>
            <button className="find" onClick={() => setFinding(true)}>
              <span>Search records, people and visits</span>
              <kbd>Ctrl K</kbd>
            </button>
            <span className="status" role="status">
              {importing ?? working}
            </span>
            {state.synthetic && <span className="synthetic">Invented records only</span>}
            <button onClick={importFiles} disabled={!!importing} title="Ctrl I">
              Import
            </button>
            <button onClick={lock} title="Ctrl L">
              Lock
            </button>
          </header>
          <main ref={main} tabIndex={-1}>
            {page()}
          </main>
        </div>
      </div>
      {finding && <Palette onClose={() => setFinding(false)} />}
      <div className={toast ? "toast on" : "toast"} role="status">
        {toast}
      </div>
    </ShellContext>
  );
}
