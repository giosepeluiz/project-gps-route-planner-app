import type { LatLng, PlanRequest, PlanResponse, RestBreak, SharedRoute } from "./engine";

/** Um local da rota (início, parada ou fim). */
export interface Place extends LatLng {
  id: string;
  label: string;
  /** Tempo de permanência, em minutos (0 = só passa). */
  dwellMinutes: number;
  /** Apelido dado pela pessoa (duplo clique no nome): vai junto no link e é lido ao abrir. */
  nickname?: string;
  /** Nome com que o local entrou (busca ou link). Diferente de `label` = renomeado. Ausente = rota antiga. */
  auto?: string;
}

export type TimeMode = "depart" | "arrive";

/** O que a pessoa montou. A lista de paradas fica na ordem mostrada (a otimizada). */
export interface RouteState {
  start: Place | null;
  /** Ida e volta: o fim é o próprio início. */
  endSame: boolean;
  end: Place | null;
  stops: Place[];
  /** id da parada → posição na lista (0 = primeira). */
  locks: Record<string, number>;
  /** Pausas para descanso (cada uma num trecho, travada). */
  breaks: RestBreak[];
  /** ids das paradas concluídas. */
  done: string[];
  timeMode: TimeMode;
  /** No "Chegar até": a parada cuja chegada cai na hora marcada (null = o fim da rota). */
  arriveAtStop: string | null;
  /** `AAAA-MM-DDThh:mm` (hora local) ou "" = agora. */
  dateTime: string;
  /** Desviar de pedágios (vai junto com a rota salva). */
  avoidTolls: boolean;
}

export const MAX_STOPS = 20;
export const APPROX_FROM = 11;
export const DUPLICATE_TOLERANCE_M = 20;
export const SHARE_ORIGIN = "https://rotas.arqueirover.de";

export const EMPTY_ROUTE: RouteState = {
  start: null,
  endSame: true,
  end: null,
  stops: [],
  locks: {},
  done: [],
  breaks: [],
  timeMode: "depart",
  arriveAtStop: null,
  dateTime: "",
  avoidTolls: false,
};

export const newId = () => crypto.randomUUID();

export function makePlace(point: LatLng, label: string, dwellMinutes = 0): Place {
  return { auto: label, id: newId(), label, lat: point.lat, lng: point.lng, dwellMinutes };
}

/** Distância em linha reta, em metros. */
export function distanceMeters(a: LatLng, b: LatLng): number {
  const rad = Math.PI / 180;
  const dLat = (b.lat - a.lat) * rad;
  const dLng = (b.lng - a.lng) * rad;
  const h = Math.sin(dLat / 2) ** 2 + Math.cos(a.lat * rad) * Math.cos(b.lat * rad) * Math.sin(dLng / 2) ** 2;
  return 2 * 6_371_008.8 * Math.asin(Math.min(1, Math.sqrt(h)));
}

export function isDuplicate(place: LatLng, others: readonly LatLng[]): boolean {
  return others.some((o) => distanceMeters(o, place) <= DUPLICATE_TOLERANCE_M);
}

/** Hora local `AAAA-MM-DDThh:mm` → ms (UTC), ou null para "agora". */
export function atMsOf(dateTime: string): number | null {
  if (!dateTime) return null;
  const ms = new Date(dateTime).getTime();
  return Number.isFinite(ms) ? ms : null;
}

const hasRoute = (r: RouteState) => r.start !== null && (r.stops.length > 0 || (!r.endSame && r.end !== null));

/** Segundos de pausa em cada trecho (índice do trecho → segundos). */
function breakLegsOf(breaks: readonly RestBreak[]): Record<number, number> {
  const out: Record<number, number> = {};
  for (const b of breaks) out[b.after] = (out[b.after] ?? 0) + b.minutes * 60;
  return out;
}

/** Pedido ao motor, ou null quando ainda não há o que planejar. */
export function buildRequest(r: RouteState): PlanRequest | null {
  if (!r.start || !hasRoute(r)) return null;
  const point = (p: Place) => ({ id: p.id, lat: p.lat, lng: p.lng, dwellMin: p.dwellMinutes });
  return {
    start: point(r.start),
    stops: r.stops.map(point),
    end: r.endSame || !r.end ? null : point(r.end),
    roundTrip: r.endSame,
    locks: r.locks,
    mode: r.timeMode,
    atMs: atMsOf(r.dateTime),
    breakSeconds: r.breaks.reduce((sum, b) => sum + b.minutes * 60, 0),
    breakLegs: breakLegsOf(r.breaks),
    avoidTolls: r.avoidTolls || undefined,
    arriveStop: r.timeMode === "arrive" && r.dateTime && r.stops.some((s) => s.id === r.arriveAtStop) ? r.arriveAtStop : null,
  };
}

/**
 * Chave do que muda o resultado. A ordem da lista fica de fora: reordenar pelo
 * resultado do cálculo não pode disparar outro cálculo.
 */
export function requestKey(r: RouteState): string | null {
  const req = buildRequest(r);
  if (!req) return null;
  const sorted = [...req.stops].sort((a, b) => a.id.localeCompare(b.id));
  return JSON.stringify({ ...req, stops: sorted });
}

/** Reordena a lista pelo resultado do cálculo (só se os mesmos ids). */
export function applyOrder(stops: readonly Place[], order: readonly string[]): Place[] {
  const byId = new Map(stops.map((s) => [s.id, s]));
  if (order.length !== stops.length || order.some((id) => !byId.has(id))) return [...stops];
  return order.map((id) => byId.get(id)!);
}

/** Ao remover uma parada, as travadas depois dela sobem uma posição. */
export function removeStop(r: RouteState, id: string): RouteState {
  const index = r.stops.findIndex((s) => s.id === id);
  if (index < 0) return r;
  const locks: Record<string, number> = {};
  for (const [lockId, position] of Object.entries(r.locks)) {
    if (lockId === id) continue;
    locks[lockId] = position > index ? position - 1 : position;
  }
  return {
    ...r,
    stops: r.stops.filter((s) => s.id !== id),
    arriveAtStop: r.arriveAtStop === id ? null : r.arriveAtStop,
    locks,
    done: r.done.filter((d) => d !== id),
  };
}

/** Trava a parada na posição em que aparece, ou destrava. */
export function toggleLock(r: RouteState, id: string): RouteState {
  const locks = { ...r.locks };
  if (locks[id] !== undefined) {
    delete locks[id];
  } else {
    const index = r.stops.findIndex((s) => s.id === id);
    if (index >= 0) locks[id] = index;
  }
  return { ...r, locks };
}

/** Chegada em cada parada (ms), na ordem da lista, a partir do resultado do cálculo. */
export function arrivals(plan: PlanResponse, stops: readonly Place[], breaks: readonly RestBreak[] = []): number[] {
  const out: number[] = [];
  let clock = plan.departAtMs;
  for (let i = 0; i < plan.legSeconds.length; i++) {
    const rest = breaks.filter((b) => b.after === i).reduce((sum, b) => sum + b.minutes, 0);
    clock += (plan.legSeconds[i] + rest * 60) * 1000;
    out.push(clock);
    const stop = stops[i];
    if (stop) clock += Math.max(0, stop.dwellMinutes) * 60_000;
  }
  return out;
}

/** O trecho final existe quando a rota volta ao início ou tem um fim. */
export const hasFinalLeg = (r: RouteState): boolean => (r.endSame && r.start !== null) || (!r.endSame && r.end !== null);

export type Row = { kind: "stop"; stop: Place; index: number } | { kind: "break"; brk: RestBreak };

/** Paradas e pausas na ordem da visita: a pausa do trecho i vem antes da parada i. */
export function rowsOf(stops: readonly Place[], breaks: readonly RestBreak[]): Row[] {
  const rows: Row[] = [];
  for (let i = 0; i <= stops.length; i++) {
    for (const brk of breaks) if (brk.after === i) rows.push({ kind: "break", brk });
    if (i < stops.length) rows.push({ kind: "stop", stop: stops[i], index: i });
  }
  return rows;
}

/**
 * Nome que vai no link: o apelido dado, ou o nome renomeado. Em rotas montadas antes da 0.4.3
 * não há como saber se o nome foi renomeado, então o nome mostrado vai junto.
 */
const sharedNickname = (p: Place): string | undefined =>
  p.nickname || (p.auto === undefined || p.auto !== p.label ? p.label.trim() || undefined : undefined);

/** Rota no formato do link compartilhável. */
export function toSharedRoute(r: RouteState): SharedRoute | null {
  if (!r.start) return null;
  const point = (p: Place) => ({ lat: p.lat, lng: p.lng, dwellMinutes: Math.round(p.dwellMinutes) });
  const time = r.dateTime ? { mode: r.timeMode, at: r.dateTime } : null;
  return {
    start: point(r.start),
    end: r.endSame ? "start" : r.end ? { point: point(r.end) } : "none",
    items: rowsOf(r.stops, r.breaks).map((row) =>
      row.kind === "break"
        ? { kind: "break" as const, minutes: row.brk.minutes }
        : { kind: "stop" as const, ...point(row.stop),
            ...(sharedNickname(row.stop) ? { nickname: sharedNickname(row.stop) } : {}),
            ...(r.locks[row.stop.id] !== undefined ? { locked: true } : {}),
            ...(r.timeMode === "arrive" && r.dateTime && r.arriveAtStop === row.stop.id ? { arriveHere: true } : {}),
          },
    ),
    time,
  };
}

type FavoritePlace = { lat: number; lng: number; label: string } | null;

/** Preenche saída e chegada padrão onde estão vazias. Com chegada padrão, o fim deixa de ser o início. */
export function withDefaultPlaces(r: RouteState, start: FavoritePlace, end: FavoritePlace): RouteState {
  let next = r;
  if (start && !next.start) next = { ...next, start: makePlace(start, start.label) };
  if (end && !next.end) next = { ...next, end: makePlace(end, end.label), endSame: false };
  return next;
}

/** A rota só tem os locais padrão (nada que a pessoa tenha montado): não há o que salvar nem retomar. */
export function onlyDefaultPlaces(r: RouteState, start: FavoritePlace, end: FavoritePlace): boolean {
  if (r.stops.length > 0 || r.breaks.length > 0 || (!start && !end)) return false;
  const same = (p: Place | null, f: FavoritePlace) => (f ? p !== null && p.lat === f.lat && p.lng === f.lng : p === null);
  return same(r.start, start) && (end ? same(r.end, end) : r.end === null);
}

const STORAGE_KEY = "rotas:route";

export function loadRoute(): RouteState {
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    if (!raw) return EMPTY_ROUTE;
    const value = JSON.parse(raw) as Partial<RouteState>;
    if (!Array.isArray(value.stops)) return EMPTY_ROUTE;
    return { ...EMPTY_ROUTE, ...value };
  } catch {
    return EMPTY_ROUTE;
  }
}

/** Tira a cópia guardada no aparelho (a tela não muda): a viagem terminou, não há o que continuar. */
export function forgetStoredRoute(): void {
  try {
    localStorage.removeItem(STORAGE_KEY);
  } catch {
    /* sem armazenamento: nada a apagar */
  }
}

export function saveRoute(r: RouteState): void {
  try {
    localStorage.setItem(STORAGE_KEY, JSON.stringify(r));
  } catch {
    /* sem armazenamento: segue sem guardar */
  }
}

/**
 * Rota de um link compartilhado → o que a tela guarda. `labels` traz o nome de cada
 * ponto, na ordem: início, paradas, fim (o link só tem coordenadas).
 */
export function routeFromShared(shared: SharedRoute, labels: readonly string[]): RouteState {
  let n = 0;
  const label = () => labels[n++] ?? "";
  const start = makePlace(shared.start, label(), shared.start.dwellMinutes ?? 0);
  const stops: Place[] = [];
  const breaks: RestBreak[] = [];
  const locks: Record<string, number> = {};
  let arriveAtStop: string | null = null;
  for (const item of shared.items) {
    if (item.kind === "break") {
      breaks.push({ id: newId(), minutes: item.minutes, after: stops.length });
    } else {
      const found = label();
      const nickname = item.nickname?.trim();
      // O apelido do link vale como o nome mostrado (e segue valendo ao exportar de novo).
      const stop = makePlace(item, nickname || found, item.dwellMinutes ?? 0);
      if (nickname) stop.nickname = nickname;
      if (item.locked) locks[stop.id] = stops.length;
      if (item.arriveHere) arriveAtStop = stop.id;
      stops.push(stop);
    }
  }
  const end = typeof shared.end === "object" ? makePlace(shared.end.point, label(), 0) : null;
  const time = shared.time;
  return {
    ...EMPTY_ROUTE,
    start,
    endSame: shared.end === "start",
    end,
    stops,
    locks,
    breaks,
    timeMode: time?.mode ?? "depart",
    dateTime: time?.at ?? "",
    arriveAtStop: time?.mode === "arrive" ? arriveAtStop : null,
  };
}

const SHARE_HOST = "rotas.arqueirover.de";

function isAllowedShareHost(host: string): boolean {
  const clean = host.replace(/\.$/, "").toLowerCase();
  return clean === SHARE_HOST || clean === `www.${SHARE_HOST}`;
}

/** Caminho e consulta de um endereço do app (`rotas.arqueirover.de`, `rotas://` ou `routes://`). */
export function sharedPathOf(url: string): { pathname: string; search: string } | null {
  const trimmed = url.trim();
  if (!trimmed || trimmed.length > 8192) return null;
  const lower = trimmed.toLowerCase();
  const candidate =
    lower === SHARE_HOST ||
    lower === `www.${SHARE_HOST}` ||
    lower.startsWith(`${SHARE_HOST}/`) ||
    lower.startsWith(`${SHARE_HOST}?`) ||
    lower.startsWith(`www.${SHARE_HOST}/`) ||
    lower.startsWith(`www.${SHARE_HOST}?`)
      ? `https://${trimmed}`
      : trimmed;
  try {
    const u = new URL(candidate);
    if (u.protocol === "https:" || u.protocol === "http:") {
      if (!isAllowedShareHost(u.hostname)) return null;
      return { pathname: u.pathname || "/", search: u.search };
    }
    if (u.protocol === "rotas:" || u.protocol === "routes:") {
      const rawPath =
        !u.hostname || isAllowedShareHost(u.hostname)
          ? u.pathname
          : `/${u.hostname}${u.pathname}`;
      const cleaned = rawPath.replace(/\/+$/, "");
      const pathname = !cleaned ? "/" : cleaned.startsWith("/") ? cleaned : `/${cleaned}`;
      return { pathname, search: u.search };
    }
  } catch {
    // endereço inválido
  }
  return null;
}

/** Confere se o texto colado ou arrastado é uma URL de rota do próprio app. */
export function isSharedRouteUrl(text: string): boolean {
  const parts = sharedPathOf(text);
  if (!parts) return false;
  return parts.pathname.startsWith("/r/") || new URLSearchParams(parts.search).has("s");
}

/** Confere estritamente se o endereço pertence ao domínio `rotas.arqueirover.de` e traz uma rota válida. */
export function isRotasDomainRouteUrl(text: string): boolean {
  const trimmed = text.trim();
  if (!trimmed || trimmed.length > 8192) return false;
  const lower = trimmed.toLowerCase();
  const candidate =
    lower.startsWith(`${SHARE_HOST}/`) ||
    lower.startsWith(`${SHARE_HOST}?`) ||
    lower.startsWith(`www.${SHARE_HOST}/`) ||
    lower.startsWith(`www.${SHARE_HOST}?`)
      ? `https://${trimmed}`
      : trimmed;
  try {
    const u = new URL(candidate);
    if (u.protocol !== "https:" && u.protocol !== "http:") return false;
    if (!isAllowedShareHost(u.hostname)) return false;
    return u.pathname.startsWith("/r/") || u.searchParams.has("s");
  } catch {
    return false;
  }
}

const ROTAS_URL_IN_TEXT = /(?:https?:\/\/)?(?:www\.)?rotas\.arqueirover\.de(?:\/[^\s<>"']*)?(?:\?[^\s<>"']*)?/gi;

/** Procura dentro de qualquer texto ou HTML arrastado uma URL válida de `rotas.arqueirover.de`. */
export function extractRotasDomainUrl(raw: string): string | null {
  const normalize = (s: string) => (/^https?:\/\//i.test(s) ? s : `https://${s}`);
  const trimmed = raw.trim();
  if (!trimmed) return null;
  if (isRotasDomainRouteUrl(trimmed)) return normalize(trimmed);
  for (const match of trimmed.matchAll(ROTAS_URL_IN_TEXT)) {
    const cleaned = match[0].replace(/[.,;:!?)\]}>'"]+$/g, "");
    if (isRotasDomainRouteUrl(cleaned)) return normalize(cleaned);
  }
  return null;
}

/** Lê todos os formatos de texto/link de um evento `drop` e extrai a URL de `rotas.arqueirover.de` (se houver). */
export function extractRotasDomainUrlFromDrop(dt: DataTransfer | null): { validUrl: string | null; hadContent: boolean } {
  if (!dt) return { validUrl: null, hadContent: false };
  const candidates: string[] = [];
  for (const type of ["text/uri-list", "URL", "text/x-moz-url", "text/plain", "text/html"]) {
    try {
      const val = dt.getData(type);
      if (val && val.trim()) candidates.push(val);
    } catch {
      // formato indisponível no navegador
    }
  }
  if (candidates.length === 0) return { validUrl: null, hadContent: false };
  for (const raw of candidates) {
    for (const line of raw.split(/\r?\n/)) {
      const cleanLine = line.trim();
      if (!cleanLine || cleanLine.startsWith("#")) continue;
      const found = extractRotasDomainUrl(cleanLine);
      if (found) return { validUrl: found, hadContent: true };
    }
    const foundInBlock = extractRotasDomainUrl(raw);
    if (foundInBlock) return { validUrl: foundInBlock, hadContent: true };
  }
  return { validUrl: null, hadContent: true };
}
