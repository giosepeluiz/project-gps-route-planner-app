import type { Locale } from "../i18n/locale";
import type { PlanResponse, ReportDoc, ReportSection, RouteChange, TripSummary } from "./engine";
import { REPORT_LABELS } from "./report-labels";
import { arrivals, type RouteState } from "./route";

export const APP_AUTHOR = "Giosepe Luiz dos Santos";

const dur = (s: number | null) => {
  if (s === null) return "—";
  const m = Math.round(s / 60);
  return m < 60 ? `${m} min` : `${Math.floor(m / 60)} h${m % 60 ? ` ${String(m % 60).padStart(2, "0")} min` : ""}`;
};
const km = (m: number | null) => (m === null ? "—" : `${(m / 1000).toFixed(1)} km`);
const time = (locale: Locale, ms: number | null) =>
  ms === null ? "—" : new Date(ms).toLocaleTimeString(locale, { hour: "2-digit", minute: "2-digit" });
const dateTime = (locale: Locale, ms: number) =>
  new Date(ms).toLocaleString(locale, { dateStyle: "short", timeStyle: "short" });

interface Context {
  locale: Locale;
  version: string;
  now: number;
  /** JPEG do mapa em base64 (sem o prefixo), se deu para capturar. */
  mapJpegBase64: string | null;
}

/** Nome do arquivo: a data e o tipo, sem caracteres que o sistema recuse. */
export function reportFileName(kind: "departure" | "final", locale: Locale, now: number): string {
  const L = REPORT_LABELS[locale];
  const d = new Date(now);
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${kind === "departure" ? L.depTitle : L.finalTitle} ${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())} ${pad(d.getHours())}${pad(d.getMinutes())}`;
}

/** Relatório de saída: a rota planejada, com horários, distâncias e pausas. */
export function departureReport(
  c: Context,
  route: RouteState,
  plan: PlanResponse,
  aiComment: string | null,
): ReportDoc | null {
  const { start, stops, endSame, end } = route;
  if (!start) return null;
  const L = REPORT_LABELS[c.locale];
  const times = arrivals(plan, stops, route.breaks);
  const meters = plan.streetLegs?.reduce((sum, leg) => sum + leg.meters, 0) ?? null;
  const total = plan.totalSeconds + plan.dwellSeconds + plan.breakSeconds;
  const endName = endSame ? L.backToStart : (end?.label ?? null);
  const restBySeconds = new Map<number, number>();
  route.breaks.forEach((b) => restBySeconds.set(b.after, (restBySeconds.get(b.after) ?? 0) + b.minutes * 60));

  const rows: string[][] = [["A", start.label, "", "", time(c.locale, plan.departAtMs), "", "", ""]];
  const legCount = plan.legSeconds.length;
  for (let i = 0; i < legCount; i++) {
    const stop = stops[i];
    const arrive = times[i];
    const dwell = stop ? stop.dwellMinutes * 60 : 0;
    const name = stop ? stop.label : endSame ? L.backToStart : (end?.label ?? "");
    rows.push([
      stop ? String(i + 1) : endSame ? "A" : "B",
      name,
      time(c.locale, arrive ?? null),
      dwell > 0 ? dur(dwell) : "",
      stop ? time(c.locale, (arrive ?? 0) + dwell * 1000) : "",
      dur(plan.legSeconds[i] ?? null),
      plan.streetLegs?.[i] ? km(plan.streetLegs[i].meters) : "",
      restBySeconds.has(i) ? dur(restBySeconds.get(i) ?? 0) : "",
    ]);
  }

  const sections: ReportSection[] = [
    {
      kind: "text",
      title: L.overview,
      text:
        L.depIntro(start.label, stops.length, endName ?? L.noEnd, dateTime(c.locale, plan.departAtMs), dateTime(c.locale, plan.arriveAtMs), dur(total), meters === null ? "" : km(meters)) +
        (plan.breakSeconds > 0 ? `\n${L.depBreaks(route.breaks.length, dur(plan.breakSeconds))}` : ""),
    },
    {
      kind: "table",
      title: L.stops,
      headers: [L.n, L.place, L.arrive, L.dwell, L.leave, L.drive, L.distance, L.rest],
      widths: [0.7, 5, 1.4, 1.6, 1.4, 1.5, 1.5, 1.3],
      alignRight: [false, false, true, true, true, true, true, true],
      rows,
    },
  ];
  if (aiComment) sections.push({ kind: "text", title: L.aiComment, text: `${aiComment}\n${L.aiNote}` });

  const stopsLabel = `${L.stopCount}: ${stops.length}`;
  return {
    title: `${L.depTitle}`,
    subtitle: `${start.label} -> ${endName ?? L.noEnd} · ${stopsLabel}`,
    kpis: [
      { label: L.departure, value: time(c.locale, plan.departAtMs) },
      { label: L.arrival, value: time(c.locale, plan.arriveAtMs) },
      { label: L.totalTime, value: dur(total) },
      { label: L.totalDistance, value: km(meters) },
      { label: L.driving, value: dur(plan.totalSeconds) },
      { label: L.dwell, value: dur(plan.dwellSeconds) },
      { label: L.restBreaks, value: dur(plan.breakSeconds) },
      { label: L.stopCount, value: String(stops.length) },
    ],
    mapTitle: L.map,
    mapJpegBase64: c.mapJpegBase64,
    sections,
    footer: L.footer(APP_AUTHOR, c.version, dateTime(c.locale, c.now)),
  };
}

/** Textos das alterações de rota no relatório final (o previsto ganha um aditivo por mudança). */
const ADJUST: Record<
  Locale,
  { original: string; adjusted: string; note: string; added: (n: number) => string; removed: (n: number) => string; changed: string }
> = {
  "pt-BR": {
    original: "previsto no início",
    adjusted: "previsto com as alterações",
    note: "As mudanças de rota feitas durante a viagem entram no previsto como aditivos; o real é comparado com o previsto já somado delas.",
    added: (n) => (n === 1 ? "Parada incluída" : `${n} paradas incluídas`),
    removed: (n) => (n === 1 ? "Parada retirada" : `${n} paradas retiradas`),
    changed: "Rota alterada",
  },
  "pt-PT": {
    original: "previsto no início",
    adjusted: "previsto com as alterações",
    note: "As mudanças de rota feitas durante a viagem entram no previsto como aditivos; o real é comparado com o previsto já somado delas.",
    added: (n) => (n === 1 ? "Paragem incluída" : `${n} paragens incluídas`),
    removed: (n) => (n === 1 ? "Paragem retirada" : `${n} paragens retiradas`),
    changed: "Rota alterada",
  },
  "en-GB": {
    original: "planned at the start",
    adjusted: "planned with the changes",
    note: "Route changes made during the trip are added to the planned figures; the actual is compared with the planned total including them.",
    added: (n) => (n === 1 ? "Stop added" : `${n} stops added`),
    removed: (n) => (n === 1 ? "Stop removed" : `${n} stops removed`),
    changed: "Route changed",
  },
  "es-ES": {
    original: "previsto al inicio",
    adjusted: "previsto con los cambios",
    note: "Los cambios de ruta hechos durante el viaje se suman a lo previsto; lo real se compara con el previsto ya sumado.",
    added: (n) => (n === 1 ? "Parada añadida" : `${n} paradas añadidas`),
    removed: (n) => (n === 1 ? "Parada quitada" : `${n} paradas quitadas`),
    changed: "Ruta cambiada",
  },
};

/** Relatório final: o previsto contra o que aconteceu na viagem. */
export function finalReport(c: Context, route: RouteState, summary: TripSummary, stopsPlanned: number): ReportDoc {
  const L = REPORT_LABELS[c.locale];
  const diff = (planned: number | null, actual: number, unit: (n: number) => string) =>
    planned === null ? "" : `${actual - planned >= 0 ? "+" : "-"}${unit(Math.abs(actual - planned))}`;
  const startLabel = route.start?.label ?? "";
  const A = ADJUST[c.locale];
  const changes = summary.changes ?? [];
  const adjusted = changes.length > 0;
  const plannedSeconds = summary.adjustedPlannedSeconds ?? summary.plannedSeconds;
  const plannedMeters = summary.adjustedPlannedMeters ?? summary.plannedMeters;
  const plannedArrive = summary.adjustedPlannedArriveAt ?? summary.plannedArriveAt;
  const sign = (n: number) => (n < 0 ? "-" : "+");
  const changeName = (ch: RouteChange) =>
    ch.added > 0 && ch.removed === 0 ? A.added(ch.added) : ch.removed > 0 && ch.added === 0 ? A.removed(ch.removed) : A.changed;
  // Com mudanças de rota, cada uma é uma linha (aditivo) entre o previsto do início e o previsto total.
  const timeRows: string[][] = adjusted
    ? [
        [`${L.totalTime} (${A.original})`, dur(summary.plannedSeconds), "", ""],
        ...changes.map((ch) => [`   ${changeName(ch)}`, `${sign(ch.deltaSeconds)}${dur(Math.abs(ch.deltaSeconds))}`, "", ""]),
        [`${L.totalTime} (${A.adjusted})`, dur(plannedSeconds), dur(summary.actualSeconds), diff(plannedSeconds, summary.actualSeconds, dur)],
      ]
    : [[L.totalTime, dur(summary.plannedSeconds), dur(summary.actualSeconds), diff(summary.plannedSeconds, summary.actualSeconds, dur)]];
  const meterRows: string[][] = adjusted
    ? [
        [`${L.distance} (${A.original})`, km(summary.plannedMeters), "", ""],
        ...changes.map((ch) => [`   ${changeName(ch)}`, `${sign(ch.deltaMeters)}${km(Math.abs(ch.deltaMeters))}`, "", ""]),
        [`${L.distance} (${A.adjusted})`, km(plannedMeters), km(summary.actualMeters), diff(plannedMeters, summary.actualMeters, km)],
      ]
    : [[L.distance, km(summary.plannedMeters), km(summary.actualMeters), diff(summary.plannedMeters, summary.actualMeters, km)]];
  const rows = [
    ...timeRows,
    [L.arrival, time(c.locale, plannedArrive), time(c.locale, summary.arrivedAt), ""],
    ...meterRows,
    [L.stopped, "", dur(summary.stoppedSeconds), ""],
    [L.avgSpeed, "", summary.averageKmh === null ? "—" : `${summary.averageKmh.toFixed(0)} km/h`, ""],
    [L.stopsDone, String(stopsPlanned), String(summary.stopsDone), ""],
  ];
  const sections: ReportSection[] = [
    {
      kind: "text",
      title: L.overview,
      text:
        L.finalIntro(dur(summary.actualSeconds), plannedSeconds === null ? null : dur(plannedSeconds), km(summary.actualMeters), summary.stopsDone, stopsPlanned) +
        (summary.averageKmh === null ? "" : `\n${L.finalSpeed(`${summary.averageKmh.toFixed(0)} km/h`, dur(summary.stoppedSeconds))}`) +
        (adjusted ? `\n${A.note}` : ""),
    },
    {
      kind: "table",
      title: L.comparison,
      headers: ["", L.planned, L.actual, L.diff],
      widths: [4, 2, 2, 2],
      alignRight: [false, true, true, true],
      rows,
    },
  ];
  return {
    title: L.finalTitle,
    subtitle: `${startLabel} · ${dateTime(c.locale, summary.arrivedAt)}`,
    kpis: [
      { label: L.totalTime, value: dur(summary.actualSeconds) },
      { label: L.totalDistance, value: km(summary.actualMeters) },
      { label: L.stopped, value: dur(summary.stoppedSeconds) },
      { label: L.stopsDone, value: `${summary.stopsDone}/${stopsPlanned}` },
    ],
    mapTitle: L.map,
    mapJpegBase64: c.mapJpegBase64,
    sections,
    footer: L.footer(APP_AUTHOR, c.version, dateTime(c.locale, c.now)),
  };
}

