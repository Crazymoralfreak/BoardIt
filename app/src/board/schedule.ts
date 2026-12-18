/** Friendly schedules for cron, and a human description of a cron line. */

export type Every =
  | { kind: "daily"; hour: number; minute: number }
  | { kind: "weekly"; days: number[]; hour: number; minute: number }
  | { kind: "hourly"; minute: number }
  | { kind: "minutes"; n: number }
  | { kind: "reboot" }
  | { kind: "custom"; cron: string };

export function toCron(e: Every): string {
  switch (e.kind) {
    case "daily":
      return `${e.minute} ${e.hour} * * *`;
    case "weekly":
      return `${e.minute} ${e.hour} * * ${[...e.days].sort().join(",") || "*"}`;
    case "hourly":
      return `${e.minute} * * * *`;
    case "minutes":
      return `*/${e.n} * * * *`;
    case "reboot":
      return "@reboot";
    case "custom":
      return e.cron.trim();
  }
}

export function validCron(s: string): boolean {
  return /^(@(reboot|hourly|daily|weekly|monthly|yearly)|([0-9*/,-]+ ){4}[0-9A-Za-z*/,-]+)$/.test(
    s.trim(),
  );
}

const pad = (n: number) => String(n).padStart(2, "0");

export interface Described {
  key:
    | "sched.d.reboot"
    | "sched.d.hourly"
    | "sched.d.daily"
    | "sched.d.weekly"
    | "sched.d.monthly"
    | "sched.d.everyMin"
    | "sched.d.hourAt"
    | "sched.d.dayAt"
    | "sched.d.daysAt"
    | "sched.d.raw";
  params: Record<string, string | number>;
}

/** Turns common cron lines into words; anything unusual stays as the raw line. */
export function describe(cron: string, dayNames: string[]): Described {
  const c = cron.trim();
  const at: Record<string, Described["key"]> = {
    "@reboot": "sched.d.reboot",
    "@hourly": "sched.d.hourly",
    "@daily": "sched.d.daily",
    "@midnight": "sched.d.daily",
    "@weekly": "sched.d.weekly",
    "@monthly": "sched.d.monthly",
  };
  if (at[c]) return { key: at[c], params: {} };
  const f = c.split(/\s+/);
  if (f.length === 5) {
    const [mi, h, dom, mon, dow] = f;
    const num = (x: string) => /^\d+$/.test(x);
    if (/^\*\/\d+$/.test(mi) && h === "*" && dom === "*" && mon === "*" && dow === "*")
      return { key: "sched.d.everyMin", params: { n: mi.slice(2) } };
    if (num(mi) && h === "*" && dom === "*" && mon === "*" && dow === "*")
      return { key: "sched.d.hourAt", params: { m: pad(Number(mi)) } };
    if (num(mi) && num(h) && dom === "*" && mon === "*") {
      const time = `${h}:${pad(Number(mi))}`;
      if (dow === "*") return { key: "sched.d.dayAt", params: { time } };
      if (/^[0-7](,[0-7])*$/.test(dow)) {
        const days = dow
          .split(",")
          .map((d) => dayNames[Number(d) % 7])
          .join(", ");
        return { key: "sched.d.daysAt", params: { time, days } };
      }
    }
  }
  return { key: "sched.d.raw", params: { cron: c } };
}
