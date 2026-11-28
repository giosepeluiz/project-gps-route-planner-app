import type { Messages } from "../i18n";
import type { PlanResponse } from "./engine";
import { formatDuration, formatTime } from "./format";
import { arrivals, type RouteState } from "./route";

/**
 * Rota em texto (Copiar e Compartilhar), no idioma da interface: saída,
 * chegada em cada parada, permanência e os links do Google Maps.
 */
export function routeText(t: Messages, route: RouteState, plan: PlanResponse, links: readonly string[]): string | null {
  const { start, stops, endSame, end } = route;
  if (!start) return null;
  const words = t.routeText;
  const total = plan.totalSeconds + plan.dwellSeconds + plan.breakSeconds;
  const times = arrivals(plan, stops, route.breaks);

  const lines = [
    words.header(formatDuration(total), formatTime(new Date(plan.departAtMs)), formatTime(new Date(plan.arriveAtMs))),
    words.start(start.label, formatTime(new Date(plan.departAtMs))),
  ];
  stops.forEach((stop, i) => {
    const arrive = times[i];
    if (arrive === undefined) return;
    const stay =
      stop.dwellMinutes > 0
        ? words.stay(formatDuration(stop.dwellMinutes * 60), formatTime(new Date(arrive + stop.dwellMinutes * 60_000)))
        : "";
    lines.push(`${i + 1}. ${stop.label} (${words.arrives(formatTime(new Date(arrive)))}${stay})`);
  });
  const finalArrive = times[stops.length];
  if (finalArrive !== undefined) {
    const label = endSame ? start.label : (end?.label ?? "");
    lines.push(`${endSame ? words.back : "B."} ${label} (${words.arrives(formatTime(new Date(finalArrive)))})`);
  }

  if (links.length > 0) lines.push("");
  links.forEach((link, i) =>
    lines.push(
      links.length === 1
        ? `${words.googleMaps}: ${link}`
        : `${words.googleMaps} (${words.part(i + 1, links.length)}): ${link}`,
    ),
  );
  return lines.join("\n");
}
