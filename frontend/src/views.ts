import {
  createElement,
  Lightbulb,
  Timer,
  History,
  Building2,
  Files,
  Settings2,
  LockKeyhole,
  UnlockKeyhole,
  CirclePlus,
  Check,
  X,
  FileDown,
  ChevronLeft,
  ChevronRight,
  Pencil,
  Archive,
  ArchiveRestore,
  Ban,
  KeyRound,
  Copy,
  FileClock,
  Square,
  Search,
  Trash2,
  ArrowRight,
  Save,
  Clock3,
  Wallet,
  CalendarDays,
  NotepadText,
  TriangleAlert,
  Users,
  ArrowUpRight,
  Activity,
} from "lucide";
import {
  duration,
  escapeHTML as e,
  localClock,
  money,
  monthLabel,
  type Customer,
  type Entry,
  type Settings,
  type Party,
  type Report,
  type ApiKey,
  type Revision,
} from "./domain.ts";

const icons = {
  Lightbulb,
  Timer,
  History,
  Building2,
  Files,
  Settings2,
  LockKeyhole,
  UnlockKeyhole,
  CirclePlus,
  Check,
  X,
  FileDown,
  ChevronLeft,
  ChevronRight,
  Pencil,
  Archive,
  ArchiveRestore,
  Ban,
  KeyRound,
  Copy,
  FileClock,
  Square,
  Search,
  Trash2,
  ArrowRight,
  Save,
  Clock3,
  Wallet,
  CalendarDays,
  NotepadText,
  TriangleAlert,
  Users,
  ArrowUpRight,
  Activity,
};
type Icon = keyof typeof icons;
const svg = Object.fromEntries(
  Object.entries(icons).map(([name, node]) => [
    name,
    createElement(node, {
      "aria-hidden": "true",
      width: "18",
      height: "18",
      "stroke-width": "1.8",
    }).outerHTML,
  ]),
);
export const btn = (
  action: string,
  icon: Icon,
  label: string,
  cls = "",
  attr = "",
) =>
  `<button type="button" data-action="${action}" class="${cls}" ${attr} title="${e(label)}" aria-label="${e(label)}">${svg[icon]}${cls.includes("icon") ? "" : `<span>${e(label)}</span>`}</button>`;
const submit = (icon: Icon, label: string, cls = "primary") =>
  `<button type="submit" class="${cls}">${svg[icon]}${e(label)}</button>`;
const brand = `<div class="brand"><img src="/bulb.svg" width="34" height="34" alt="">zarovicka</div>`;
const fields = (party?: Party, prefix = "") => `
<label>Jméno nebo název firmy<input required maxlength="150" name="${prefix}name" value="${e(party?.name)}"></label>
<label>IČO<input name="${prefix}ico" maxlength="32" value="${e(party?.ico)}"></label>
<label>Adresa<input name="${prefix}address" maxlength="350" value="${e(party?.address)}"></label>`;
const zone = (selected = "Europe/Prague") =>
  `<label>Časové pásmo<select name="timezone">${[...new Set([selected, "UTC", ...Intl.supportedValuesOf("timeZone")])].map((z) => `<option ${selected === z ? "selected" : ""}>${e(z)}</option>`).join("")}</select></label>`;
const rate = (value?: number, prefix = "") =>
  `<label>Hodinová sazba v Kč vč. DPH<input required inputmode="decimal" placeholder="1 200,00" name="${prefix}rate" value="${value == null ? "" : (value / 100).toFixed(2).replace(".", ",")}"></label>`;
const note = (value = "") =>
  `<label>Poznámka<textarea name="note" rows="3" maxlength="4000" placeholder="Co jste dělali?">${e(value)}</textarea></label>`;
export const locked = (initialized: boolean) =>
  `<main class="gate">${brand}${
    initialized
      ? `
<form id="unlock">
 <h1>Odemknout</h1><label>Hlavní heslo<input name="password" type="password" required autocomplete="current-password" autofocus></label>
 ${submit("UnlockKeyhole", "Odemknout")}</form>`
      : `
<form id="setup" novalidate>
 <fieldset>
  <small>Krok 1 ze 3</small><h1>Zabezpečení</h1>
  <label>Inicializační kód<input name="token" required spellcheck="false" type="password" autocomplete="off"></label>
  <small><code>docker compose exec zarovicka zarovicka setup-token</code></small>
  <label>Hlavní heslo<input name="password" type="password" required autocomplete="new-password" minlength="12" placeholder="Nejméně 12 znaků"></label>
  <label>Potvrzení hesla<input name="confirm" type="password" required autocomplete="new-password" minlength="12"></label>
  <label class="check"><input type="checkbox" required>Rozumím, že hlavní heslo nelze změnit ani obnovit. Po jeho ztrátě se do webu nepřihlásím.</label>
 </fieldset>
 <fieldset hidden><small>Krok 2 ze 3</small><h1>Moje údaje</h1>${fields()}${zone()}</fieldset>
 <fieldset hidden><small>Krok 3 ze 3</small><h1>První odběratel</h1>
  <label class="check"><input type="checkbox" name="first" checked>Přidat odběratele</label>
  <div id="first-fields">${fields(undefined, "first_")}${rate(undefined, "first_")}</div>
 </fieldset>
 <div class="actions">${btn("previous", "ChevronLeft", "Zpět", "", "hidden")}${submit("ArrowRight", "Pokračovat")}</div>
</form>`
  }</main>`;

export const sections = {
  timer: ["Timer", "Měření"],
  history: ["History", "Historie"],
  customers: ["Building2", "Odběratelé"],
  reports: ["Files", "Výkazy"],
  settings: ["Settings2", "Nastavení"],
} as const;
export type Section = keyof typeof sections;
export const shell = (page: Section) =>
  `<header><div class="wrap">${brand}<nav aria-label="Hlavní">${Object.entries(
    sections,
  )
    .map(([id, [icon, name]]) =>
      btn(
        "page:" + id,
        icon,
        name,
        page === id ? "selected" : "",
        page === id ? 'aria-current="page"' : "",
      ),
    )
    .join(
      "",
    )}</nav>${btn("lock", "LockKeyhole", "Zamknout", "lock")}</div></header><main class="wrap" id="content"></main>`;
const title = (name: string, action = "") =>
  `<div class="heading"><h1>${name}</h1>${action}</div>`;
const empty = (icon: Icon, label: string, add = "") =>
  `<div class="empty">${svg[icon]}<p>${e(label)}</p>${add}</div>`;
const badge = (name: string) =>
  `<span class="avatar c${(name.codePointAt(0)! + name.length) % 5}" aria-hidden="true">${e(name.trim().slice(0, 2).toUpperCase())}</span>`;
const fmt = (value: number) => value.toLocaleString("cs-CZ");
const customerSelect = (
  customers: Customer[],
  selected: number,
  all = false,
  attr = "",
) =>
  `<select name="customer_id" required aria-label="Odběratel" ${attr}>${all ? '<option value="0">Všichni odběratelé</option>' : ""}${customers.map((c) => `<option value="${c.id}" ${selected === c.id ? "selected" : ""}>${e(c.name)}${c.archived ? " (archiv)" : ""}</option>`).join("")}</select>`;
const monthChooser = (m: string) =>
  `<div class="month">${btn("month:-1", "ChevronLeft", "Předchozí měsíc", "icon")}<label><span>${monthLabel(m)}</span><input type="month" value="${m}" name="month" aria-label="Měsíc"></label>${btn("month:1", "ChevronRight", "Další měsíc", "icon")}</div>`;
const stats = (r: Report, prices = true) => `<div class="stats">
<div>${svg.Clock3}<span>Odpracováno</span><strong>${duration(r.seconds)}</strong></div>
<div>${svg.FileClock}<span>Účtováno</span><strong>${fmt(r.minutes)} min</strong></div>
${prices ? `<div>${svg.Wallet}<span>Celkem vč. DPH</span><strong>${money(r.amount)}</strong></div>` : ""}</div>`;
type Clock = ReturnType<typeof localClock>;
const addClient = btn(
  "add-customer",
  "CirclePlus",
  "Přidat odběratele",
  "primary",
);
const ticking = (entry?: Entry) =>
  `<time ${entry ? `data-start="${entry.start}"` : ""}>00:00:00</time>`;
export function dashboard(
  customers: Customer[],
  selected: number,
  timers: Entry[],
  r: Report,
  clock: Clock,
  today: number,
) {
  const current = timers.find((t) => t.customer_id === selected);
  const client = customers.find((c) => c.id === selected);
  const day = new Date(today * 1000).toLocaleDateString("cs-CZ", {
    timeZone: r.settings.timezone,
    weekday: "long",
    day: "numeric",
    month: "long",
    year: "numeric",
  });
  return (
    title("Měření", `<span class="today">${svg.CalendarDays}${e(day)}</span>`) +
    `
 <section class="tracker"><div class="control">
 ${
   client
     ? `<div class="choose">${badge(client.name)}${customerSelect(customers, selected, false, 'id="pick"')}${btn("add-customer", "CirclePlus", "Přidat odběratele", "icon")}</div>
 <button class="bulb ${current ? "lit" : ""}" type="button" data-action="${current ? "stop:" + current.id : "start"}" aria-label="${current ? "Zhasnout a ukončit práci" : "Rozsvítit a začít práci"}" title="${current ? "Zhasnout" : "Rozsvítit"}">
 <span>${svg.Lightbulb}</span></button>
 <div class="elapsed">${ticking(current)}</div>
 <div class="state ${current ? "running" : ""}">${current ? `Měření běží od ${clock.time(current.start)}` : "Připraveno k měření"}</div>
 <div class="scratch">${svg.NotepadText}<textarea aria-label="Poznámka k práci" id="scratch" name="note" rows="2" maxlength="4000" placeholder="Poznámka k práci…" data-id="${current?.id ?? 0}">${e(current?.note)}</textarea>${current ? btn("save-note", "Check", "Uložit poznámku", "icon", "disabled") : ""}</div>`
     : empty("Lightbulb", "Pro první měření přidejte odběratele.", addClient)
 }
 </div>
 <div class="overview"><div class="subhead"><h2>Právě probíhá <span class="count">${timers.length}</span></h2>${btn("add-entry", "CirclePlus", "Přidat práci", "subtle", client ? "" : "hidden")}</div>
 <div class="active-list">${timers.length ? timers.map((t) => `<div class="active ${t.id === current?.id ? "focused" : ""}"><button class="details" data-action="select:${t.customer_id}">${badge(t.customer_name)}<span><b>${e(t.customer_name)}</b><small>${e(t.note || "Bez poznámky")}</small></span>${ticking(t)}</button>${btn("stop:" + t.id, "Square", "Ukončit práci pro " + t.customer_name, "icon stop")}</div>`).join("") : empty("Activity", "Žádné spuštěné měření")}</div>
 <div class="subhead"><h2 class="cap">${monthLabel(r.month)}</h2>${btn("page:reports", "ArrowUpRight", "Výkazy", "subtle")}</div>${stats(r)}
 </div></section>`
  );
}
export function customersPage(list: Customer[], archived: boolean) {
  const data = list.filter((c) => c.archived === archived);
  return (
    title("Odběratelé", addClient) +
    `<div class="filters"><div class="switch">${btn("archive-tab:0", "Users", "Aktivní", archived ? "" : "selected")}${btn("archive-tab:1", "Archive", "Archiv", archived ? "selected" : "")}</div></div>` +
    (data.length
      ? data
          .map(
            (
              c,
            ) => `<article class="row">${badge(c.name)}<div class="cell"><b>${e(c.name)}</b><small>${[c.ico ? "IČO " + e(c.ico) : "", e(c.address)].filter(Boolean).join(" · ")}</small></div>
 <div class="rate"><b>${money(c.rate)}/h</b><small>včetně DPH</small></div>
 <div class="actions">${btn("edit-customer:" + c.id, "Pencil", "Upravit odběratele", "icon")}${btn("archive:" + c.id, archived ? "ArchiveRestore" : "Archive", archived ? "Obnovit" : "Archivovat", "icon")}</div></article>`,
          )
          .join("")
      : empty(
          "Building2",
          archived ? "Archiv je prázdný." : "Zatím žádní odběratelé.",
        ))
  );
}
export const scopes: Record<string, string> = {
  read: "Čtení dat a výkazů",
  write: "Měření a přidání práce",
  correct: "Opravy a storno",
};
export function settingsPage(s: Settings, keys: ApiKey[], clock: Clock) {
  return (
    title("Nastavení") +
    `<section class="settings"><form id="settings"><h2>Moje údaje</h2>${fields(s)}${zone(s.timezone)}${submit("Save", "Uložit změny")}</form>
 <div><div class="subhead"><h2>API klíče</h2>${btn("add-key", "CirclePlus", "Nový klíč", "outlined")}</div>
 ${keys.length ? keys.map((k) => `<article class="row">${svg.KeyRound}<div class="cell"><b>${e(k.name)}</b><small>${e(k.scopes.map((scope) => scopes[scope]).join(" · "))}</small><small>Vytvořeno ${clock.full(k.created_at)}</small></div>${btn("revoke:" + e(k.id), "Trash2", "Zrušit klíč", "icon danger")}</article>`).join("") : empty("KeyRound", "Žádné aktivní klíče")}</div></section>`
  );
}
export function historyPage(
  customers: Customer[],
  filter: number,
  month: string,
  q: string,
  offset: number,
  rows: Entry[],
  limit: number,
  clock: Clock,
) {
  return (
    title(
      "Historie",
      btn(
        "add-entry",
        "CirclePlus",
        "Přidat práci",
        "primary",
        customers.some((c) => !c.archived) ? "" : "hidden",
      ),
    ) +
    `
 <form class="filters" id="filter">${monthChooser(month)}${customerSelect(customers, filter, true)}<div class="search"><input name="q" type="search" value="${e(q)}" placeholder="Hledat v poznámkách" aria-label="Hledat v poznámkách">${btn("search", "Search", "Hledat", "icon")}</div></form>
 ${
   rows.length
     ? rows
         .slice(0, limit)
         .map(
           (
             t,
           ) => `<article class="row history ${t.cancelled ? "cancelled" : ""}">
 <div class="cell"><b>${e(t.customer_name)}</b> ${t.cancelled ? "<small>Stornováno</small>" : ""}<small>${clock.span(t.start, t.end!)}</small><p>${e(t.note)}</p></div>
 <b>${duration(t.end! - t.start)}</b><div class="actions">${btn("revisions:" + t.id, "History", "Historie změn", "icon")}${t.cancelled ? "" : btn("edit:" + t.id, "Pencil", "Upravit práci", "icon") + btn("cancel:" + t.id, "Ban", "Stornovat", "icon danger")}</div></article>`,
         )
         .join("")
     : empty("History", "V tomto výběru nejsou žádné záznamy.")
 }
 ${offset || rows.length > limit ? `<div class="pager">${btn("prev", "ChevronLeft", "Předchozí", "icon", offset ? "" : "disabled")}Strana ${1 + offset / limit}${btn("next", "ChevronRight", "Další", "icon", rows.length > limit ? "" : "disabled")}</div>` : ""}`
  );
}
export function reportsPage(
  customers: Customer[],
  selected: number,
  month: string,
  prices: boolean,
  r: Report | undefined,
  clock: Clock,
  query: string,
) {
  if (!r)
    return (
      title("Výkazy") +
      empty("Files", "Pro první výkaz přidejte odběratele.", addClient)
    );
  const party = (p: Party) =>
    `<b>${e(p.name)}</b><small>${e(p.address)} ${p.ico ? "IČO " + e(p.ico) : ""}</small>`;
  return (
    title("Výkazy") +
    `<div class="filters">${monthChooser(month)}${customerSelect(customers, selected)}
 <label class="check"><input type="checkbox" name="prices" ${prices ? "checked" : ""}>Zahrnout ceny</label>
 <div class="actions">${["pdf", "csv"].map((ext) => `<a class="outlined" ${r.incomplete || !r.rows.length ? 'aria-disabled="true"' : `href="/api/v1/reports/monthly.${ext}?${e(query)}" download`}>${svg.FileDown}${ext.toUpperCase()}</a>`).join("")}</div></div>
 ${r.incomplete ? `<p class="warning">${svg.TriangleAlert} Výkaz není úplný. Před stažením ukončete probíhající měření.</p>` : ""}
 <div class="parties"><div><small>Dodavatel</small>${party(r.settings)}</div><div><small>Odběratel</small>${party(r.customer!)}</div></div>
 ${stats(r, prices)}
 ${
   r.rows.length
     ? `<table><thead><tr><th>Začátek a konec</th><th>Poznámka</th><th>Doba</th><th>Minuty</th>${prices ? "<th>Sazba / h</th><th>Cena vč. DPH</th>" : ""}</tr></thead><tbody>${r.rows
         .map(
           (t) => `<tr>
 <td>${clock.span(t.start, t.end!)}</td><td>${e(t.note)}</td><td data-label="Doba">${duration(t.seconds)}</td><td data-label="Minuty">${fmt(t.minutes)}</td>${prices ? `<td data-label="Sazba / h">${money(t.rate)}</td><td data-label="Cena vč. DPH">${money(t.amount)}</td>` : ""}</tr>`,
         )
         .join("")}</tbody></table>`
     : empty("Files", "V tomto měsíci není dokončená práce.")
 }`
  );
}
export function modal(
  name: string,
  body: string,
  action = "Uložit",
  danger = false,
) {
  return `<form id="modal"><div class="subhead"><h2 id="dialog-title">${e(name)}</h2>${btn("close", "X", "Zavřít", "icon")}</div>${body}<div class="actions">${action ? btn("close", "X", "Zrušit") + submit("Check", action, danger ? "red" : "primary") : btn("close", "Check", "Zavřít", "primary")}</div></form>`;
}
export const customerFields = (c?: Customer) => fields(c) + rate(c?.rate);
export function workFields(
  list: Customer[],
  selected: number,
  today: number,
  clock: Clock,
  s: Settings,
  t?: Entry,
) {
  return `<label>Odběratel${customerSelect(
    list.filter((c) => !c.archived || t?.customer_id === c.id),
    t?.customer_id ?? selected,
    false,
    'data-original="' + (t?.customer_id ?? selected) + '"',
  )}</label>
 <label>Začátek<input name="start" type="datetime-local" step="1" required value="${clock.stamp(t?.start ?? today - 3600)}"></label>
 <label>Konec<input name="end" type="datetime-local" step="1" required value="${clock.stamp(t?.end ?? today)}"></label>
 <small>${e(s.timezone)}</small>${t ? rate(t.rate) : ""}${note(t?.note)}`;
}
export const noteFields = note;
export function keyFields() {
  return `<label>Název klíče<input name="name" required maxlength="80"></label><h3>Oprávnění</h3>${Object.entries(
    scopes,
  )
    .map(
      ([id, name]) =>
        `<label class="check"><input type="checkbox" name="scopes" value="${id}">${name}</label>`,
    )
    .join("")}<small>Klíč funguje i při zamčeném webu a po restartu.</small>`;
}
export const showKey = (value: string) =>
  `<label>API klíč<input readonly id="secret" spellcheck="false" value="${e(value)}"></label>${btn("copy", "Copy", "Kopírovat", "outlined")}<p>Uložte klíč na bezpečné místo. Po zavření jej už nelze zobrazit.</p>`;
export const revisionsView = (rows: Revision[], clock: Clock) =>
  rows
    .map(
      (r) => `<article class="revision">
 <b>${clock.full(r.at)}</b> · ${e(r.actor)}<small>Předchozí údaje</small><p>${e(r.entry.customer_name)} · ${money(r.entry.rate)}/h</p>
 <p>${clock.full(r.entry.start)} – ${r.entry.end == null ? "probíhá" : clock.full(r.entry.end)}</p><p>${e(r.entry.note)}</p></article>`,
    )
    .join("") || empty("History", "Zatím žádné změny.");
