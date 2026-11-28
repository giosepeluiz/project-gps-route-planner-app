/**
 * Rotas salvas: o retrato completo guardado no banco local e as contas para montá-lo e para
 * reabri-lo. Tudo o que o relatório precisa vem daqui: nenhuma consulta a serviço externo.
 */
import type { AiState } from "../components/AiComment";
import type { PlanResponse, RouteMeta } from "./engine";
import { arrivals, type RouteState } from "./route";

/** Versão do formato do retrato (para ler rotas salvas por versões mais antigas, se um dia mudar). */
export const SNAPSHOT_VERSION = 1;

/** O que se guarda de cada rota, em `data`. */
export interface RouteSnapshot {
  version: number;
  /** Versão do app que salvou. */
  savedWith: string;
  /** Locais (com os apelidos), permanências, travas, pausas, horário, pedágios… */
  route: RouteState;
  /** Todos os números do cálculo, o traçado pelas ruas e a fonte dos dados. */
  plan: PlanResponse | null;
  /** Chegada em cada parada (ms), na ordem da lista. */
  arrivals: number[];
  /** O texto da IA (comentário e sugestão), se houve. */
  ai: Pick<AiState, "tier" | "review" | "verdict" | "signature"> | null;
}

export function snapshotOf(route: RouteState, plan: PlanResponse | null, ai: AiState | null, version: string): RouteSnapshot {
  return {
    version: SNAPSHOT_VERSION,
    savedWith: version,
    route,
    plan,
    arrivals: plan && plan.legSeconds.length >= route.stops.length ? arrivals(plan, route.stops, route.breaks) : [],
    ai: ai && ai.status === "done" && ai.review ? { tier: ai.tier, review: ai.review, verdict: ai.verdict, signature: ai.signature } : null,
  };
}

/** As colunas resumidas que as listas, a busca e os filtros usam. */
export function metaOf(route: RouteState, plan: PlanResponse | null, ai: AiState | null, nickname: string, favorite: boolean): RouteMeta {
  const meters = plan?.streetLegs?.reduce((sum, leg) => sum + leg.meters, 0) ?? 0;
  const total = plan ? plan.totalSeconds + plan.dwellSeconds + plan.breakSeconds : 0;
  return {
    nickname: nickname.trim(),
    startLabel: route.start?.label ?? "",
    endLabel: route.endSame ? "" : (route.end?.label ?? ""),
    roundTrip: route.endSame,
    stopsCount: route.stops.length,
    totalSeconds: total,
    totalMeters: meters,
    departAt: plan?.departAtMs ?? null,
    arriveAt: plan?.arriveAtMs ?? null,
    sourceLabel: plan?.source.label ?? "",
    lockedCount: plan?.lockedCount ?? 0,
    hasAi: Boolean(ai && ai.status === "done" && ai.review),
    favorite,
    placeLabels: [route.start, ...route.stops, route.endSame ? null : route.end].filter((p) => p !== null).map((p) => p.label),
  };
}

/**
 * Assinatura do que a pessoa montou, para saber se mudou desde que salvou: os locais e o que
 * vale para o cálculo. O horário "agora" e a ordem calculada não contam como mudança.
 */
export function routeSignature(r: RouteState): string {
  return JSON.stringify({
    s: r.start && [r.start.lat, r.start.lng, r.start.label],
    e: r.endSame ? "same" : r.end && [r.end.lat, r.end.lng, r.end.label],
    p: r.stops.map((p) => [p.lat, p.lng, p.label, p.dwellMinutes]),
    l: Object.keys(r.locks)
      .sort()
      .map((id) => [r.stops.findIndex((s) => s.id === id), r.locks[id]]),
    b: r.breaks.map((b) => [b.after, b.minutes]),
    t: r.timeMode === "arrive" ? [r.timeMode, r.dateTime, r.arriveAtStop] : "depart",
    a: r.avoidTolls,
  });
}

/** Há alguma coisa montada que valha guardar? */
export const hasContent = (r: RouteState): boolean => r.start !== null && (r.stops.length > 0 || (!r.endSame && r.end !== null));

/** "Praça do Comércio → 3 paradas → Belém" (ida e volta: "Praça do Comércio → 3 paradas → volta"). */
export function routeTitle(
  m: Pick<RouteMeta, "nickname" | "startLabel" | "endLabel" | "roundTrip" | "stopsCount">,
  stopsText: (n: number) => string,
  backText: string,
): { nickname: string; line: string } {
  const end = m.roundTrip ? backText : m.endLabel || "…";
  return { nickname: m.nickname, line: `${shortPlace(m.startLabel)} → ${stopsText(m.stopsCount)} → ${shortPlace(end)}` };
}

/** Nome curto de um lugar: a parte antes da primeira vírgula. */
export function shortPlace(label: string): string {
  const head = label.split(",")[0]?.trim() ?? "";
  return head.length > 0 ? head : label;
}

/** "agora", "há 3 h", "ontem", "12/11/2026": o quanto faz que a rota foi salva. */
export function relativeDate(ms: number, now: number, locale: string): string {
  const diff = now - ms;
  const rtf = new Intl.RelativeTimeFormat(locale, { numeric: "auto" });
  const minutes = Math.round(diff / 60_000);
  if (minutes < 1) return rtf.format(0, "second");
  if (minutes < 60) return rtf.format(-minutes, "minute");
  const hours = Math.round(minutes / 60);
  if (hours < 24) return rtf.format(-hours, "hour");
  const days = Math.round(hours / 24);
  if (days < 7) return rtf.format(-days, "day");
  return new Date(ms).toLocaleDateString(locale);
}

/** Apelido inicial sugerido ao salvar: a data por extenso no idioma da aplicação ("27 de novembro de 2026"). */
export function defaultRouteNickname(date: Date, locale: string): string {
  return new Intl.DateTimeFormat(locale, {
    day: "numeric",
    month: "long",
    year: "numeric",
  }).format(date);
}

/** Bytes legíveis: "1.2 MB". */
export function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(0)} KB`;
  if (bytes < 1024 ** 3) return `${(bytes / 1024 ** 2).toFixed(1)} MB`;
  return `${(bytes / 1024 ** 3).toFixed(1)} GB`;
}
