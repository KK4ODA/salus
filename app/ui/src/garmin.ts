import { useCallback, useRef } from "react";
import { call, Fault, type ExportStep, type PickedExport, type SyncStep } from "./api";
import { explainCode, many, today } from "./words";

export interface GarminWork {
  /** Asks for the ZIP file and reads it. */
  readExport(): Promise<void>;
  fetchNow(): Promise<void>;
}

interface Shell {
  tell(text: string): void;
  fail(error: unknown): void;
  changed(): void;
  setWorking(text: string): void;
}

const counts = (added: number, changed: number) =>
  added + changed === 0
    ? "Nothing new."
    : [added && `${added.toLocaleString("en-US")} new`, changed && `${changed.toLocaleString("en-US")} corrected`]
        .filter(Boolean)
        .join(", ") + ".";

/** The two long jobs with Garmin. They go on while the person looks at another page. */
export function useGarmin({ tell, fail, changed, setWorking }: Shell) {
  const busy = useRef(false);

  const alone = useCallback(
    async (job: () => Promise<void>) => {
      if (busy.current) return tell(explainCode("garmin_busy"));
      busy.current = true;
      try {
        await job();
      } finally {
        busy.current = false;
        setWorking("");
        changed();
      }
    },
    [changed, setWorking, tell],
  );

  const readExport = useCallback(
    () =>
      alone(async () => {
        try {
          const { file, inside } = await call<PickedExport>("garmin_pick_export");
          let [added, corrected, bad] = [0, 0, 0];
          for (let number = 0; ; number++) {
            if (number < inside.files) setWorking(`Reading Garmin file ${number + 1} of ${inside.files}`);
            const step = await call<ExportStep>("garmin_import", { file, number });
            if (!step) break;
            if (step === "Unreadable") bad++;
            else if (step !== "Known") {
              added += step.Read.added;
              corrected += step.Read.changed;
            }
          }
          tell(
            `Export read. ${counts(added, corrected)}${bad ? ` ${many(bad, "file")} inside could not be read.` : ""}`,
          );
        } catch (e) {
          fail(e);
        }
      }),
    [alone, fail, setWorking, tell],
  );

  /** All steps of one visit to Garmin. Returns the code of what stopped it. */
  const fetchAll = useCallback(async () => {
    let began: string | null = null;
    let most = 0;
    let [added, corrected] = [0, 0];
    for (;;) {
      const step: SyncStep = await call<SyncStep>("garmin_sync", { today: today(), began });
      began = step.began;
      added += step.kept.added;
      corrected += step.kept.changed;
      most ||= step.left;
      if (step.stopped || !step.left) return { stopped: step.stopped, text: counts(added, corrected) };
      setWorking(`Fetching from Garmin, ${Math.round(100 - (100 * step.left) / Math.max(most, step.left))}%`);
    }
  }, [setWorking]);

  const fetchNow = useCallback(
    () =>
      alone(async () => {
        setWorking("Fetching from Garmin");
        try {
          const { stopped, text } = await fetchAll();
          tell(stopped ? explainCode(stopped) : `Fetched from Garmin. ${text}`);
        } catch (e) {
          fail(e);
        }
      }),
    [alone, fail, fetchAll, setWorking, tell],
  );

  /** By itself, every few hours. What stops it shows on the dashboard, not here. */
  const fetchQuietly = useCallback(async () => {
    if (busy.current) return;
    await alone(async () => {
      setWorking("Fetching from Garmin");
      try {
        await fetchAll();
      } catch (e) {
        if (e instanceof Fault && e.code === "garmin_busy") return;
        throw e;
      }
    });
  }, [alone, fetchAll, setWorking]);

  return { readExport, fetchNow, fetchQuietly };
}
