export interface Party {
  name: string;
  ico: string;
  address: string;
}
export interface Settings extends Party {
  timezone: string;
  last_customer_id: number | null;
}
export interface Customer extends Party {
  id: number;
  rate: number;
  archived: boolean;
}
export interface Entry {
  id: number;
  customer_id: number;
  customer_name: string;
  start: number;
  end: number | null;
  note: string;
  rate: number;
  cancelled: boolean;
  version: number;
}
export interface Revision {
  at: number;
  actor: string;
  entry: Entry;
}
export interface Report {
  month: string;
  customer: Customer | null;
  settings: Settings;
  rows: (Entry & Totals)[];
  incomplete: boolean;
  seconds: number;
  minutes: number;
  amount: number;
}
interface Totals {
  seconds: number;
  minutes: number;
  amount: number;
}
export interface ApiKey {
  id: string;
  name: string;
  scopes: string[];
  created_at: number;
}
export interface Status {
  initialized: boolean;
  authenticated: boolean;
  now: number;
}
export const escapeHTML = (text: unknown) =>
  String(text ?? "")
    .replaceAll("&", "&amp;")
    .replaceAll("<", "&lt;")
    .replaceAll(">", "&gt;")
    .replaceAll('"', "&quot;")
    .replaceAll("'", "&#39;");
export const pad = (n: number) => String(n).padStart(2, "0");
export const money = (cents: number) =>
  (cents / 100).toLocaleString("cs-CZ", { style: "currency", currency: "CZK" });
export function readRate(value: string) {
  if (!/^\d{1,8}([,.]\d{1,2})?$/.test(value))
    throw new Error("Zadejte sazbu v Kč, např. 1250 nebo 850,50.");
  const [whole, fraction = ""] = value.replace(",", ".").split(".");
  return Number(whole) * 100 + Number(fraction.padEnd(2, "0"));
}
export function duration(seconds: number) {
  const sec = Math.max(0, Math.floor(seconds));
  return [Math.floor(sec / 3600), Math.floor(sec / 60) % 60, sec % 60]
    .map(pad)
    .join(":");
}
export function localClock(timezone: string) {
  const iso = new Intl.DateTimeFormat("sv-SE", {
    timeZone: timezone,
    year: "numeric",
    month: "2-digit",
    day: "2-digit",
    hour: "2-digit",
    minute: "2-digit",
    second: "2-digit",
    hourCycle: "h23",
  });
  const stamp = (t: number) => iso.format(t * 1000).replace(" ", "T");
  const month = (t: number) => stamp(t).slice(0, 7);
  const time = (t: number) => stamp(t).slice(11);
  const date = (t: number) =>
    new Date(t * 1000).toLocaleDateString("cs-CZ", {
      timeZone: timezone,
      day: "numeric",
      month: "short",
      year: "numeric",
    });
  const full = (t: number) => date(t) + " " + time(t);
  const span = (s: number, e: number) =>
    full(s) +
    " – " +
    (stamp(s).slice(0, 10) === stamp(e).slice(0, 10) ? time(e) : full(e));
  function parse(value: string, original?: number | null) {
    const normalized = value.length === 16 ? value + ":00" : value;
    if (original != null && stamp(original) === normalized) return original;
    const wall = Date.parse(normalized + "Z") / 1000;
    if (!Number.isFinite(wall)) throw new Error("Zadejte platné datum a čas.");
    // Derive candidate offsets on both sides of a possible DST transition.
    const candidates = [wall - 86400, wall, wall + 86400].map(
      (t) => wall + t - Date.parse(stamp(t) + "Z") / 1000,
    );
    const matches = [
      ...new Set(candidates.filter((t) => stamp(t) === normalized)),
    ];
    if (matches.length === 0)
      throw new Error("Tento čas v zadaném pásmu neexistuje.");
    if (matches.length > 1)
      throw new Error(
        "Tento čas nastává při změně času dvakrát. Zvolte jiný čas.",
      );
    return matches[0];
  }
  return { stamp, month, time, date, full, span, parse };
}
export const monthLabel = (month: string) =>
  new Date(month + "-01T12:00Z").toLocaleDateString("cs-CZ", {
    month: "long",
    year: "numeric",
    timeZone: "UTC",
  });
export function shiftMonth(month: string, step: number) {
  const d = new Date(month + "-01T12:00Z");
  d.setUTCMonth(d.getUTCMonth() + step);
  return d.toISOString().slice(0, 7);
}
