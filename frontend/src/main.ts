import "@fontsource-variable/inter";
import "./style.css";
import {
  duration,
  escapeHTML as e,
  localClock,
  shiftMonth,
  readRate,
  type Customer,
  type Entry,
  type Settings,
  type Report,
  type ApiKey,
  type Revision,
  type Status,
} from "./domain.ts";
import * as ui from "./views.ts";

const $ = <T extends HTMLElement = HTMLElement>(selector: string) =>
  document.querySelector<T>(selector)!;
const app = $("#app");
const dialog = $<HTMLDialogElement>("dialog");
let msgTimer: number;
function notify(text: string, error = false) {
  const box = dialog.open ? $("#dialog-msg") : $("#notice");
  box.textContent = text;
  box.classList.toggle("error", error);
  clearTimeout(msgTimer);
  msgTimer = window.setTimeout(() => (box.textContent = ""), 5500);
}
function problem(err: unknown) {
  notify(
    err instanceof Error ? err.message : "Nastala chyba. Opakujte akci.",
    true,
  );
}
let phase = 0;
let logged = false;
let page: ui.Section = "timer";
let settings: Settings;
let customers: Customer[] = [];
let timers: Entry[] = [];
let history: Entry[] = [];
let clock = localClock("Europe/Prague");
let offset = 0;
let month = "";
let followCurrent = true;
let prices = true;
let reportClient = 0;
let selected = 0;
let filter = 0;
let search = "";
let archive = false;
let generation = 0;
let renderedDay = "";
let saveTimer = 0;
let delta = 0;
let events: EventSource | undefined;
let lastActivity = 0,
  lastTouch = 0;
let submitting = false,
  dirty = false;
const limit = 40;
const drafts = new Map<number, string>();
const now = () => Math.floor((Date.now() + delta) / 1000);
const input = (form: FormData, name: string) => String(form.get(name) ?? "");
const party = (form: FormData, prefix = "") => ({
  name: input(form, prefix + "name").trim(),
  ico: input(form, prefix + "ico").trim(),
  address: input(form, prefix + "address").trim(),
});
const customer = (form: FormData, prefix = "") => ({
  ...party(form, prefix),
  rate: readRate(input(form, prefix + "rate")),
});

async function api<T>(path: string, method = "GET", body?: object): Promise<T> {
  const res = await fetch("/api/v1/" + path, {
    method,
    headers: {
      "X-Zarovicka": "1",
      ...(body ? { "Content-Type": "application/json" } : {}),
    },
    body: body ? JSON.stringify(body) : undefined,
    cache: "no-store",
  });
  if (res.status === 401 && logged) gate(true);
  const result = await res
    .json()
    .catch(() => ({ error: "Neplatná odpověď serveru." }));
  if (!res.ok || result.error)
    throw new Error(result.error || "Akce se nezdařila.");
  return result;
}
const send = <T>(path: string, body: object = {}, method = "POST") =>
  api<T>(path, method, body);
function gate(initialized: boolean) {
  phase = 0;
  generation++;
  logged = false;
  clearTimeout(saveTimer);
  events?.close();
  events = undefined;
  customers = [];
  history = [];
  timers = [];
  selected = reportClient = filter = offset = 0;
  month = search = "";
  archive = dirty = false;
  prices = followCurrent = true;
  page = "timer";
  drafts.clear();
  settings = {
    name: "",
    address: "",
    ico: "",
    timezone: "Europe/Prague",
    last_customer_id: null,
  };
  clock = localClock(settings.timezone);
  close();
  $("#notice").textContent = "";
  app.innerHTML = ui.locked(initialized);
  $("main input").focus();
}
async function openWeb() {
  const s = await api<Status>("status");
  delta = s.now * 1000 - Date.now();
  if (!s.authenticated) {
    gate(s.initialized);
    return;
  }
  logged = true;
  lastActivity = lastTouch = Date.now();
  app.innerHTML = ui.shell(page);
  events?.close();
  const stream = new EventSource("/api/v1/events");
  events = stream;
  events.onmessage = (ev) => {
    if (events !== stream) return;
    if (ev.data === "locked") gate(true);
    else change();
  };
  let missed = false;
  events.onerror = () => {
    missed = true;
    api<Status>("status")
      .then((s) => {
        if (events === stream && !s.authenticated) gate(true);
      })
      .catch(() => {});
  };
  events.onopen = () => {
    if (events === stream && missed) {
      missed = false;
      change();
    }
  };
  await refresh();
}
function change() {
  if (!logged) return;
  if (submitting || dialog.open || (page === "settings" && dirty)) {
    dirty = true;
    return;
  }
  refresh().catch(problem);
}
function tick() {
  if (!logged) return;
  if (Date.now() - lastActivity >= 30 * 60000) {
    lock().catch(problem);
    return;
  }
  if (
    !document.hidden &&
    page === "timer" &&
    renderedDay &&
    renderedDay !== clock.stamp(now()).slice(0, 10)
  ) {
    renderedDay = "";
    change();
  }
  for (const t of document.querySelectorAll<HTMLTimeElement>(
    "time[data-start]",
  )) {
    const next = duration(now() - Number(t.dataset.start));
    if (t.textContent !== next) t.textContent = next;
  }
}
function scheduleNote(timer: Entry) {
  clearTimeout(saveTimer);
  const note = drafts.get(timer.customer_id);
  if (note === undefined) return;
  saveTimer = window.setTimeout(async () => {
    if (!logged || drafts.get(timer.customer_id) !== note) return;
    if (submitting) {
      scheduleNote(timer);
      return;
    }
    try {
      const result = await send<Entry>(
        "timers/" + timer.id,
        { note, version: timer.version },
        "PATCH",
      );
      if (!logged) return;
      const index = timers.findIndex((t) => t.id === timer.id);
      if (index !== -1) timers[index] = result;
      if (drafts.get(timer.customer_id) === note)
        drafts.delete(timer.customer_id);
      else scheduleNote(result);
      change();
    } catch (error) {
      problem(error);
    }
  }, 1400);
}
setInterval(tick, 1000);
document.addEventListener("visibilitychange", () => {
  if (!document.hidden) tick();
});
function activity() {
  if (!logged) return;
  if (Date.now() - lastActivity >= 30 * 60000) {
    lock().catch(problem);
    return;
  }
  lastActivity = Date.now();
  if (lastActivity - lastTouch >= 30000) {
    lastTouch = lastActivity;
    send("touch").catch(problem);
  }
}
for (const name of ["pointerdown", "keydown", "input", "wheel"])
  document.addEventListener(name, activity, { passive: true });
async function lock() {
  gate(true);
  await send("lock");
}
window.addEventListener("pagehide", () => {
  if (logged) gate(true);
});
window.addEventListener("pageshow", (ev) => {
  if (ev.persisted) openWeb().catch(problem);
});
async function refresh() {
  if (!logged) return;
  const request = ++generation;
  const [s, list] = await Promise.all([
    api<Settings>("settings"),
    api<Customer[]>("customers"),
  ]);
  if (request !== generation) return;
  settings = s;
  customers = list;
  clock = localClock(s.timezone);
  const active = list.filter((c) => !c.archived);
  const today = now();
  const current = clock.month(today);
  if (!month || followCurrent) month = current;
  if (!active.some((c) => c.id === selected))
    selected =
      active.find((c) => c.id === s.last_customer_id)?.id ?? active[0]?.id ?? 0;
  let html = "";
  if (page === "timer") {
    const [running, summary] = await Promise.all([
      api<Entry[]>("timers"),
      api<Report>("reports/monthly?month=" + current + "&summary=true"),
    ]);
    if (request !== generation) return;
    timers = running;
    renderedDay = clock.stamp(today).slice(0, 10);
    html = ui.dashboard(active, selected, timers, summary, clock, today);
  } else if (page === "customers") {
    html = ui.customersPage(list, archive);
  } else if (page === "settings") {
    const keys = await api<ApiKey[]>("keys");
    html = ui.settingsPage(s, keys, clock);
  } else if (page === "history") {
    const params = new URLSearchParams({
      month,
      q: search,
      limit: String(limit + 1),
      offset: String(offset),
    });
    if (filter) params.set("customer_id", String(filter));
    const entries = await api<Entry[]>("entries?" + params);
    if (request !== generation) return;
    history = entries;
    html = ui.historyPage(
      list,
      filter,
      month,
      search,
      offset,
      history,
      limit,
      clock,
    );
  } else {
    reportClient = reportClient || selected || list[0]?.id;
    const query = new URLSearchParams({
      customer_id: String(reportClient),
      month,
      prices: String(prices),
    }).toString();
    const report = reportClient
      ? await api<Report>("reports/monthly?" + query)
      : undefined;
    html = ui.reportsPage(
      list,
      reportClient,
      month,
      prices,
      report,
      clock,
      query,
    );
  }
  if (request !== generation) return;
  const focus = document.activeElement;
  const preserve =
    (focus instanceof HTMLTextAreaElement && focus.id === "scratch") ||
    (focus instanceof HTMLInputElement && focus.name === "q");
  const caret = preserve ? [focus.selectionStart, focus.selectionEnd] : [];
  app.innerHTML = ui.shell(page);
  $("#content").innerHTML = html;
  dirty = false;
  const scratch = $<HTMLTextAreaElement>("#scratch");
  if (scratch && drafts.has(selected)) {
    scratch.value = drafts.get(selected)!;
    const save = $<HTMLButtonElement>("[data-action=save-note]");
    if (save) save.disabled = false;
  }
  if (preserve) {
    const el = $<HTMLInputElement>(focus.id ? "#scratch" : "[name=q]");
    if (el) {
      el.focus({ preventScroll: true });
      el.setSelectionRange(caret[0], caret[1]);
    }
  }
  tick();
}
type Save = (form: FormData) => Promise<void>;
let save: Save | undefined;
function show(html: string, handler?: Save) {
  if (!logged) return;
  save = handler;
  dialog.innerHTML = html + '<p role="alert" id="dialog-msg"></p>';
  if (!dialog.open) dialog.showModal();
  dialog.querySelector<HTMLElement>("input,textarea,select")?.focus();
}
function close() {
  save = undefined;
  dialog.close();
  dialog.innerHTML = "";
}
dialog.oncancel = (ev) => {
  ev.preventDefault();
  if (!submitting || !save) {
    close();
    if (dirty) change();
  }
};
function setupStep(step: number) {
  phase = step;
  document
    .querySelectorAll("fieldset")
    .forEach((el, i) => (el.hidden = step !== i));
  $("[data-action=previous]").hidden = step === 0;
  $("#setup [type=submit]").lastChild!.textContent =
    step === 2 ? "Vytvořit úložiště" : "Pokračovat";
  $("fieldset:not([hidden]) input")?.focus();
}
async function onSubmit(form: HTMLFormElement) {
  const data = new FormData(form);
  if (form.id === "setup") {
    const current = $("fieldset:not([hidden])");
    for (const input of current.querySelectorAll("input"))
      if (!input.reportValidity()) return;
    if (input(data, "password") !== input(data, "confirm"))
      throw new Error("Hesla se neshodují.");
    if (phase < 2) {
      setupStep(phase + 1);
      return;
    }
    await send("setup", {
      token: input(data, "token").trim(),
      password: input(data, "password"),
      settings: { ...party(data), timezone: input(data, "timezone") },
      customer: data.has("first") ? customer(data, "first_") : undefined,
    });
    return openWeb();
  }
  if (form.id === "unlock") {
    await send("unlock", { password: input(data, "password") });
    return openWeb();
  }
  if (form.id === "settings") {
    await send(
      "settings",
      { ...party(data), timezone: input(data, "timezone") },
      "PATCH",
    );
    notify("Změny byly uloženy.");
    return refresh();
  }
  if (form.id === "filter") {
    offset = 0;
    search = input(data, "q");
    return refresh();
  }
  if (form.id === "modal" && save) {
    const handler = save;
    await handler(data);
    if (save === handler) close();
    return refresh();
  }
}
async function select(id: number) {
  await send("settings", { last_customer_id: id }, "PATCH");
  selected = id;
  await refresh();
}
async function action(command: string) {
  const [name, arg] = command.split(":");
  const id = Number(arg);
  if (name === "previous") {
    setupStep(phase - 1);
    return;
  }
  if (name === "retry") {
    return openWeb();
  }
  if (!logged) return;
  const client = customers.find((c) => c.id === id);
  const entry = history.find((t) => t.id === id);
  switch (name) {
    case "lock":
      return lock();
    case "close":
      close();
      if (dirty) await refresh();
      return;
    case "copy":
      await navigator.clipboard.writeText($<HTMLInputElement>("#secret").value);
      notify("Klíč zkopírován.");
      return;
    case "page":
      page = arg as ui.Section;
      window.scrollTo(0, 0);
      break;
    case "archive-tab":
      archive = !!id;
      break;
    case "month":
      month = shiftMonth(month, id);
      followCurrent = false;
      offset = 0;
      break;
    case "prev":
      offset = Math.max(0, offset - limit);
      break;
    case "next":
      offset += limit;
      break;
    case "search":
      offset = 0;
      break;
    case "select":
      return select(id);
    case "start": {
      await send("timers", {
        customer_id: selected,
        note: drafts.get(selected) ?? "",
      });
      drafts.delete(selected);
      break;
    }
    case "save-note": {
      const timer = timers.find((t) => t.customer_id === selected)!;
      const note = drafts.get(selected);
      clearTimeout(saveTimer);
      await send(
        "timers/" + timer.id,
        { note, version: timer.version },
        "PATCH",
      );
      if (drafts.get(selected) === note) drafts.delete(selected);
      notify("Poznámka uložena.");
      break;
    }
    case "stop": {
      const timer = timers.find((t) => t.id === id)!;
      const t = await send<Entry>("timers/" + id + "/stop", {
        note: drafts.get(timer.customer_id),
        version: timer.version,
      });
      drafts.delete(timer.customer_id);
      show(
        ui.modal(
          "Hotovo · " + duration(t.end! - t.start),
          ui.noteFields(t.note),
        ),
        async (data) => {
          if (input(data, "note") !== t.note)
            await send(
              "entries/" + id,
              { note: input(data, "note"), version: t.version },
              "PATCH",
            );
        },
      );
      break;
    }
    case "add-customer":
    case "edit-customer": {
      show(
        ui.modal(
          client ? "Upravit odběratele" : "Nový odběratel",
          ui.customerFields(client),
        ),
        async (data) => {
          const c = await send<Customer>(
            client ? "customers/" + id : "customers",
            customer(data),
            client ? "PATCH" : "POST",
          );
          if (!client) {
            archive = false;
            selected = c.id;
            await send("settings", { last_customer_id: c.id }, "PATCH");
          }
        },
      );
      return;
    }
    case "archive": {
      show(
        ui.modal(
          client!.archived ? "Obnovit odběratele" : "Archivovat odběratele",
          "<p>" + e(client!.name) + "</p>",
          client!.archived ? "Obnovit" : "Archivovat",
        ),
        async () => {
          await send(
            "customers/" + id,
            { archived: !client!.archived },
            "PATCH",
          );
        },
      );
      return;
    }
    case "edit":
    case "add-entry": {
      show(
        ui.modal(
          entry ? "Upravit práci" : "Přidat práci",
          ui.workFields(
            customers,
            filter || selected,
            now(),
            clock,
            settings,
            entry,
          ),
        ),
        async (data) => {
          const payload = {
            customer_id: Number(data.get("customer_id")),
            note: input(data, "note"),
            version: entry?.version,
            rate:
              entry && data.has("rate")
                ? readRate(input(data, "rate"))
                : undefined,
            start: clock.parse(input(data, "start"), entry?.start),
            end: clock.parse(input(data, "end"), entry?.end),
          };
          if (payload.start >= payload.end)
            throw new Error("Konec práce musí následovat po začátku.");
          await send(
            entry ? "entries/" + id : "entries",
            payload,
            entry ? "PATCH" : "POST",
          );
        },
      );
      return;
    }
    case "revisions": {
      const rows = await api<Revision[]>("entries/" + id + "/revisions");
      show(ui.modal("Historie změn", ui.revisionsView(rows, clock), ""));
      return;
    }
    case "cancel": {
      show(
        ui.modal(
          "Stornovat práci?",
          `<p>${e(entry!.customer_name)} · ${clock.full(entry!.start)}</p><p>Práce se již nezapočítá do výkazu.</p>`,
          "Stornovat",
          true,
        ),
        async () => {
          await send("entries/" + id + "/cancel", { version: entry!.version });
        },
      );
      return;
    }
    case "add-key": {
      show(
        ui.modal("Nový API klíč", ui.keyFields(), "Vytvořit"),
        async (data) => {
          if (!data.has("scopes"))
            throw new Error("Vyberte alespoň jedno oprávnění.");
          const key = await send<{ token: string }>("keys", {
            name: input(data, "name"),
            scopes: data.getAll("scopes"),
          });
          show(ui.modal("Nový API klíč", ui.showKey(key.token), ""));
        },
      );
      return;
    }
    case "revoke": {
      show(
        ui.modal(
          "Zrušit API klíč?",
          "<p>Klíč ihned přestane fungovat.</p>",
          "Zrušit klíč",
          true,
        ),
        async () => {
          await send("keys/" + encodeURIComponent(arg), {}, "DELETE");
        },
      );
      return;
    }
  }
  await refresh();
}
async function perform(run: () => Promise<void>) {
  if (submitting) return;
  submitting = true;
  document.body.setAttribute("aria-busy", "true");
  try {
    await run();
  } catch (err) {
    problem(err);
  } finally {
    submitting = false;
    document.body.removeAttribute("aria-busy");
  }
}
document.addEventListener("click", (ev) => {
  const el = (ev.target as Element).closest<HTMLElement>("[data-action]");
  if (submitting && !save && el?.dataset.action === "close") {
    close();
    return;
  }
  if (el?.dataset.action === "lock" && submitting) {
    lock().catch(problem);
    return;
  }
  if (el?.dataset.action) perform(() => action(el.dataset.action!));
});
document.addEventListener("submit", (ev) => {
  ev.preventDefault();
  perform(() => onSubmit(ev.target as HTMLFormElement));
});
document.addEventListener("input", (ev) => {
  const el = ev.target as HTMLInputElement;
  if (el.id === "scratch") {
    drafts.set(selected, el.value);
    const timer = timers.find((t) => t.customer_id === selected);
    if (timer) scheduleNote(timer);
    const saveButton = $<HTMLButtonElement>("[data-action=save-note]");
    if (saveButton) saveButton.disabled = false;
  }
  if (el.name === "q") search = el.value;
  if (el.form?.id === "settings") dirty = true;
});
document.addEventListener("change", (ev) => {
  const el = ev.target as HTMLInputElement;
  if (el.name === "first") {
    $("#first-fields").hidden = !el.checked;
    document
      .querySelectorAll<HTMLInputElement>("#first-fields input")
      .forEach((i) => (i.disabled = !el.checked));
  }
  if (dialog.open && el.name === "customer_id") {
    const rate = $<HTMLInputElement>("dialog input[name=rate]");
    if (rate) {
      rate.disabled = el.value !== el.dataset.original;
      rate.closest("label")!.hidden = rate.disabled;
    }
  }
  if (!logged || dialog.open) return;
  if (el.id === "pick") {
    perform(() => select(Number(el.value)));
    return;
  }
  if (el.name === "month" && /^\d{4}-\d{2}$/.test(el.value)) {
    month = el.value;
    followCurrent = false;
  } else if (el.name === "prices") prices = el.checked;
  else if (el.name === "customer_id") {
    if (page === "reports") reportClient = Number(el.value);
    else filter = Number(el.value);
  } else return;
  offset = 0;
  refresh().catch(problem);
});
openWeb().catch((err) => {
  app.innerHTML =
    '<main class="gate">' +
    ui.btn("retry", "ArrowRight", "Zkusit znovu", "primary") +
    "</main>";
  problem(err);
});
