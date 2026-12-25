import type { Kind } from "./api";

type How = "measured" | "estimate" | "score";
type Shape = "number" | "duration" | "time";
export interface About {
  code: string;
  name: string;
  unit: string;
  how: How;
  shape: Shape;
  digits: number;
  what: string;
}

const m = (code: string, name: string, unit: string, how: How, what: string, digits = 0, shape: Shape = "number"): About => ({
  code, name, unit, how, what, digits, shape,
});
const time = (code: string, name: string, how: How, what: string, shape: Shape = "duration") => m(code, name, "", how, what, 0, shape);

/** Every measurement, in the order of the page. */
export const groups: [string, About[]][] = [
  [
    "Heart",
    [
      m("resting_heart", "Resting heart rate", "bpm", "measured", "The heart rate at rest that Garmin works out for each day."),
      m("hrv", "Heart rate variability at night", "ms", "measured", "The average difference between heartbeats during the night."),
      m("lowest_heart", "Lowest heart rate", "bpm", "measured", "The lowest value of the day. One bad reading is enough to change it."),
      m("highest_heart", "Highest heart rate", "bpm", "measured", "The highest value of the day. One bad reading is enough to change it."),
    ],
  ],
  [
    "Sleep",
    [
      time("sleep", "Time asleep", "estimate", "Estimated from movement and heart rate. This is not a sleep study."),
      m("sleep_score", "Sleep score", "of 100", "score", "Garmin's own score. Garmin does not publish how it is made."),
      time("deep_sleep", "Deep sleep", "estimate", "Watches often mistake one stage of sleep for another."),
      time("rem_sleep", "REM sleep", "estimate", "Watches often mistake one stage of sleep for another."),
      time("light_sleep", "Light sleep", "estimate", "Watches often mistake one stage of sleep for another."),
      time("awake", "Awake at night", "estimate", "Lying awake without moving can count as sleep."),
      time("bedtime", "Fell asleep", "estimate", "Local time. Only the connection gives it, the export does not.", "time"),
      time("wake_time", "Woke up", "estimate", "Local time. Only the connection gives it, the export does not.", "time"),
      time("nap", "Naps", "estimate", "Only naps that the watch noticed."),
      m("sleep_heart", "Heart rate asleep", "bpm", "measured", "The average of the night."),
      m("sleep_breathing", "Breathing asleep", "per minute", "estimate", "Estimated from the heartbeat.", 1),
      m("sleep_oxygen", "Oxygen asleep", "%", "estimate", "A watch is no medical oximeter. Cold skin and a loose band change the value."),
    ],
  ],
  [
    "Stress and recovery",
    [
      m("stress", "Stress", "of 100", "score", "Garmin's own score from the heartbeat. It cannot tell worry from a cold or a coffee."),
      m("battery_high", "Body Battery, highest", "of 100", "score", "Garmin's own score."),
      m("battery_low", "Body Battery, lowest", "of 100", "score", "Garmin's own score."),
    ],
  ],
  [
    "Activity",
    [
      m("steps", "Steps", "", "measured", "Counted from the movement of the wrist."),
      m("distance", "Distance", "km", "estimate", "From steps and, in some sessions, satellites.", 1),
      m("moderate_minutes", "Moderate activity", "min", "estimate", "Minutes that Garmin counts as moderate."),
      m("vigorous_minutes", "Vigorous activity", "min", "estimate", "Minutes that Garmin counts as vigorous."),
      m("vo2max", "VO2 max", "ml/kg/min", "estimate", "Estimated from heart rate and pace, not measured in a laboratory.", 1),
    ],
  ],
  [
    "Body",
    [
      m("weight", "Weight", "kg", "measured", "From a scale, or typed into Garmin Connect.", 1),
      m("body_fat", "Body fat", "%", "estimate", "Scales estimate it from electrical resistance.", 1),
    ],
  ],
];
const all = new Map(groups.flatMap(([, list]) => list.map((a) => [a.code, a])));
export const about = (code: string): About => all.get(code) ?? m(code, code, "", "estimate", "");

export const hows: Record<How, string> = {
  measured: "Measured by the watch or scale",
  estimate: "Estimated by the watch",
  score: "Garmin's own score",
};

export const kinds: Record<Kind, string> = {
  daily: "daily values",
  sleep: "sleep",
  hrv: "heart rate variability",
  weight: "weight",
  vo2max: "VO2 max",
  exercise: "exercise sessions",
};

const two = (n: number) => String(n).padStart(2, "0");
const minutes = (n: number) => {
  const all = Math.round(Math.abs(n) * 60);
  const [h, min] = [Math.floor(all / 60), all % 60];
  return h ? `${h} h ${min} min` : `${min} min`;
};

/** A value in words, without the unit where the page shows it elsewhere. */
export function show(a: About, n: number, unit = true): string {
  if (a.shape === "duration") return minutes(n);
  if (a.shape === "time") {
    const day = (Math.round(n * 60) + 48 * 60) % (24 * 60);
    return `${two(Math.floor(day / 60))}:${two(day % 60)}`;
  }
  const text = n.toLocaleString("en-US", { minimumFractionDigits: a.digits, maximumFractionDigits: a.digits });
  return unit && a.unit ? `${text} ${a.unit}` : text;
}

/** How much more or less, with its sign. */
export function difference(a: About, n: number): string {
  // A mean deserves one digit more than a single value.
  const fine = a.shape === "number" ? { ...a, digits: a.code === "steps" ? 0 : a.digits + 1 } : { ...a, shape: "duration" as const };
  const text = show(fine, Math.abs(n));
  if (!/[1-9]/.test(text.replace(a.unit, ""))) return "the same";
  return `${n > 0 ? "+" : "−"}${text.replace(" of 100", " points")}`;
}
export const showMean = (a: About, n: number) =>
  show(a.shape === "number" && a.code !== "steps" ? { ...a, digits: a.digits + 1 } : a, n);
