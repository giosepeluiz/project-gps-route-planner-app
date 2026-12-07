import { invoke, isTauri } from "@tauri-apps/api/core";

/**
 * Única porta da interface para o motor Rust (crates/rotas-core).
 * Os componentes nunca chamam `invoke` direto.
 */

export interface LatLng {
  lat: number;
  lng: number;
}

/** Erro do motor, já com o tipo para escolher a mensagem. */
export class EngineError extends Error {
  constructor(
    readonly kind: "noRoute" | "invalid" | "failed",
    message: string,
  ) {
    super(message);
  }
}

async function call<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  try {
    return await invoke<T>(command, args);
  } catch (e) {
    if (typeof e === "object" && e !== null && "kind" in e) {
      const { kind, message } = e as { kind: EngineError["kind"]; message: string };
      throw new EngineError(kind, message);
    }
    throw new EngineError("failed", String(e));
  }
}

export const inApp = isTauri;

export async function engineVersion(): Promise<string | null> {
  return isTauri() ? invoke<string>("engine_version") : null;
}

export interface ServiceStatus {
  tomtom: boolean;
  openrouteservice: boolean;
  gemini: boolean;
  groq: boolean;
  nominatim: boolean;
  engineVersion: string;
}

export const serviceStatus = () => call<ServiceStatus>("service_status");

// ---------- Planejamento ----------

export interface PlanPoint {
  id: string;
  lat: number;
  lng: number;
  dwellMin?: number;
}

export interface PlanRequest {
  start: PlanPoint;
  stops: PlanPoint[];
  end: PlanPoint | null;
  roundTrip: boolean;
  /** id da parada → posição na visita (0 = primeira parada) */
  locks: Record<string, number>;
  mode: "depart" | "arrive";
  /** ms desde 1970 (UTC); null = agora */
  atMs: number | null;
  /** Soma das pausas para descanso, em segundos. */
  breakSeconds?: number;
  /** Pausas por trecho (índice do trecho → segundos): vale no "Chegar até" uma parada. */
  breakLegs?: Record<number, number>;
  /** Modo "Chegar até": id da parada cuja chegada cai na hora marcada; sem ela, a chegada ao fim. */
  arriveStop?: string | null;
  heading?: number | null;
  /** Desviar de pedágios (o servidor aplica). */
  avoidTolls?: boolean;
}

export interface RouteLeg {
  /** [lng, lat] */
  coordinates: [number, number][];
  seconds: number;
  meters: number;
}

export interface PlanResponse {
  order: string[];
  legSeconds: number[];
  totalSeconds: number;
  dwellSeconds: number;
  breakSeconds: number;
  typedSeconds: number;
  bestSeconds: number;
  exact: boolean;
  lockedCount: number;
  departAtMs: number;
  arriveAtMs: number;
  source: { name: string; label: string; trafficAware: boolean; estimated: boolean };
  streetLegs: RouteLeg[] | null;
  streetSource: string | null;
  checkedSeconds: number | null;
  arrival: { iterations: number; converged: boolean } | null;
}

export const planRoute = (request: PlanRequest) => call<PlanResponse>("plan_route", { request });

// ---------- Lugares ----------

export interface PlaceHit {
  lat: number;
  lng: number;
  label: string | null;
  source: "coords" | "link" | "address";
}

export interface BBox {
  west: number;
  south: number;
  east: number;
  north: number;
}

export const resolvePlace = (text: string, bbox?: BBox | null) =>
  call<PlaceHit | null>("resolve_place", { text, bbox: bbox ?? null });

export interface Labeled {
  label: string;
  provider: string;
}

export const reversePlace = (lat: number, lng: number) => call<Labeled | null>("reverse_place", { lat, lng });
export const areaLabel = (lat: number, lng: number) => call<Labeled | null>("area_label", { lat, lng });

export interface Suggestion extends LatLng {
  label: string;
  detail: string;
}

export const suggestPlaces = (query: string, near?: LatLng | null) =>
  call<Suggestion[]>("suggest_places", { query, near: near ?? null });

// ---------- Saída ----------

export const googleMapsLinks = (points: LatLng[], mobile = false) =>
  call<string[]>("google_maps_links", { points, mobile });

export interface NavigationApp {
  id: "google" | "waze" | "apple";
  name: string;
  href: string;
}

export const navigationLinks = (lat: number, lng: number) => call<NavigationApp[]>("navigation_links", { lat, lng });

export interface SharedPoint {
  lat: number;
  lng: number;
  dwellMinutes: number;
  locked?: boolean;
  arriveHere?: boolean;
  /** Apelido da parada, se a pessoa deu um (vai em `n<k>=` no link). */
  nickname?: string;
}

export type SharedItem = ({ kind: "stop" } & SharedPoint) | { kind: "break"; minutes: number };

export interface SharedRoute {
  start: SharedPoint;
  end: "none" | "start" | { point: SharedPoint };
  items: SharedItem[];
  time: { mode: "depart" | "arrive"; at: string } | null;
}

export const parseSharedRoute = (pathname: string, search: string) =>
  call<SharedRoute | null>("parse_shared_route", { pathname, search });

export const parseSharedUrl = (url: string) =>
  call<SharedRoute | null>("parse_shared_url", { url });

export const takePendingUrls = () =>
  isTauri() ? call<string[]>("take_pending_urls") : Promise.resolve<string[]>([]);

export const sharedRoutePath = (route: SharedRoute) => call<string>("shared_route_path", { route });

// ---------- IA ----------

export interface ReviewResult {
  explanation: string;
  backtracking: boolean;
  suggestion: string | null;
  suggestedStops: number[] | null;
}

export interface ReviewOutcome {
  tier: "primária" | "backup" | "local";
  provider: string | null;
  review: ReviewResult | null;
}

export interface ReviewArgs {
  labels: string[];
  legMinutes: number[];
  roundTrip: boolean;
  lockedCount: number;
  stopCount?: number;
  exact: boolean;
  language: string;
}

export const aiReview = (args: ReviewArgs) => call<ReviewOutcome>("ai_review", { args });
export interface ParseOutcome {
  tier: ReviewOutcome["tier"];
  places: string[];
}

export const aiParsePlaces = (text: string) => call<ParseOutcome>("ai_parse_places", { text });

export const judgeSuggestion = (currentSeconds: number, suggestedSeconds: number) =>
  call<{ faster: boolean; diffSeconds: number }>("judge_suggestion", { currentSeconds, suggestedSeconds });

export const locksFromSuggestion = (stopIds: string[], suggestedStops: number[]) =>
  call<Record<string, number> | null>("locks_from_suggestion", { stopIds, suggestedStops });

// ---------- Pausas e reordenação ----------

/** Pausa para descanso: tempo parado no caminho, sem local, travada num trecho. */
export interface RestBreak {
  id: string;
  minutes: number;
  /** Quantas paradas vêm antes dela (0 = entre o início e a primeira parada). */
  after: number;
}

export interface Reordered {
  stopIds: string[];
  locks: Record<string, number>;
  breaks: RestBreak[];
}

/** `adjacent`: duas pausas juntas. `edge`: pausa depois da última parada de uma rota sem fim. */
export class ReorderRefused extends Error {
  constructor(readonly reason: "adjacent" | "edge") {
    super(reason);
  }
}

/** Arrasta a linha `from` da lista (paradas e pausas juntas) para `to`. */
export async function reorderRows(args: {
  stopIds: string[];
  locks: Record<string, number>;
  breaks: RestBreak[];
  from: number;
  to: number;
  hasFinal: boolean;
}): Promise<Reordered> {
  try {
    return await invoke<Reordered>("reorder_rows", { args });
  } catch (e) {
    if (e === "adjacent" || e === "edge") throw new ReorderRefused(e);
    throw new EngineError("failed", String(e));
  }
}

export const normalizeBreaks = (breaks: RestBreak[], stopCount: number, hasFinal: boolean, removedIndex: number | null) =>
  call<RestBreak[]>("normalize_breaks", { breaks, stopCount, hasFinal, removedIndex });

// ---------- Localização do aparelho ----------

export class LocationFailure extends Error {
  constructor(
    readonly kind: "denied" | "unsupported" | "failed",
    detail: string,
  ) {
    super(detail);
  }
}

/** Posição do aparelho, com a incerteza em metros quando se sabe. */
export interface DevicePosition extends LatLng {
  accuracy?: number;
  /** Quando o aparelho mediu (ms desde 1970), se informa. Sem isto vale o momento da leitura. */
  at?: number;
  /** Direção em graus (só com o carro andando) e velocidade em m/s, se o aparelho informa. */
  heading?: number | null;
  speed?: number | null;
}

function browserPosition(): Promise<DevicePosition> {
  return new Promise((resolve, reject) => {
    if (!("geolocation" in navigator)) {
      reject(new LocationFailure("unsupported", "sem geolocalização"));
      return;
    }
    navigator.geolocation.getCurrentPosition(
      (p) => resolve({ lat: p.coords.latitude, lng: p.coords.longitude, accuracy: p.coords.accuracy }),
      (e) => reject(new LocationFailure(e.code === e.PERMISSION_DENIED ? "denied" : "failed", `${e.code}: ${e.message}`)),
      { enableHighAccuracy: true, timeout: 15_000, maximumAge: 30_000 },
    );
  });
}

/** Posição do aparelho: API nativa no Windows, a do navegador nas outras plataformas. */
/** No Android, a localização vem do plugin do Tauri (pede a permissão na primeira vez). */
async function androidGeo() {
  const geo = await import("@tauri-apps/plugin-geolocation");
  let permission = await geo.checkPermissions();
  if (permission.location === "prompt" || permission.location === "prompt-with-rationale") {
    permission = await geo.requestPermissions(["location"]);
  }
  if (permission.location !== "granted") throw new LocationFailure("denied", "permissão negada");
  return geo;
}

type AndroidFix = Awaited<ReturnType<Awaited<ReturnType<typeof androidGeo>>["getCurrentPosition"]>>;
const fromAndroid = (p: AndroidFix): DevicePosition => ({
  lat: p.coords.latitude,
  lng: p.coords.longitude,
  accuracy: p.coords.accuracy,
  at: p.timestamp,
  heading: p.coords.heading,
  speed: p.coords.speed,
});

async function androidPosition(): Promise<DevicePosition> {
  const geo = await androidGeo();
  try {
    // maximumAge 0: nunca a última posição guardada (pode ser antiga ou de rede), sempre uma leitura nova.
    return fromAndroid(await geo.getCurrentPosition({ enableHighAccuracy: true, timeout: 15_000, maximumAge: 0 }));
  } catch (e) {
    throw new LocationFailure("failed", String(e));
  }
}

/**
 * Leitura contínua do GPS para a viagem (Android): uma posição por segundo, com o horário
 * da medição, a direção e a velocidade do aparelho. Bem melhor que pedir uma posição de
 * tempos em tempos, que devolve leituras repetidas ou de rede e faz o carro "pular".
 * Devolve a função que para a leitura, ou `null` onde isto não existe (usa-se a leitura avulsa).
 */
export async function watchDevicePosition(onPosition: (p: DevicePosition) => void): Promise<(() => void) | null> {
  if (!(isTauri() && /Android/i.test(navigator.userAgent))) return null;
  try {
    const geo = await androidGeo();
    // Neste plugin, "timeout" é o intervalo entre as leituras.
    const id = await geo.watchPosition({ enableHighAccuracy: true, timeout: 1_000, maximumAge: 0 }, (p) => {
      if (p) onPosition(fromAndroid(p));
    });
    return () => void geo.clearWatch(id).catch(() => null);
  } catch {
    return null;
  }
}

export async function deviceLocation(): Promise<DevicePosition> {
  if (isTauri() && /Android/i.test(navigator.userAgent)) return androidPosition();
  if (isTauri()) {
    try {
      return await invoke<DevicePosition>("device_location");
    } catch (e) {
      const err = e as { kind?: string; message?: string };
      if (err.kind !== "unsupported") {
        throw new LocationFailure(err.kind === "denied" ? "denied" : "failed", err.message ?? String(e));
      }
    }
  }
  return browserPosition();
}

// ---------- Relatórios em PDF ----------

export type ReportSection =
  | { kind: "table"; title: string; headers: string[]; widths: number[]; alignRight: boolean[]; rows: string[][] }
  | { kind: "text"; title: string; text: string };

export interface ReportDoc {
  title: string;
  subtitle: string;
  kpis: { label: string; value: string }[];
  mapTitle: string;
  /** JPEG do mapa em base64, sem o prefixo data:. */
  mapJpegBase64: string | null;
  sections: ReportSection[];
  footer: string;
}

/** Gera o PDF, guarda em Documentos/Routes Planner e abre; devolve o caminho. */
export const saveReport = (doc: ReportDoc, fileName: string) =>
  call<{ path: string; pdfBase64: string }>("save_report", { doc, fileName });

// ---------- Rotas salvas (banco local) ----------

/** As colunas resumidas de uma rota salva (listas, busca, filtros e ordem). */
export interface RouteMeta {
  nickname: string;
  startLabel: string;
  endLabel: string;
  roundTrip: boolean;
  stopsCount: number;
  totalSeconds: number;
  totalMeters: number;
  departAt: number | null;
  arriveAt: number | null;
  sourceLabel: string;
  lockedCount: number;
  hasAi: boolean;
  favorite: boolean;
  /** Nomes de todos os locais (entram na busca). */
  placeLabels: string[];
}

export interface RouteSummary extends RouteMeta {
  id: string;
  createdAt: number;
  updatedAt: number;
  enabled: boolean;
  hasMap: boolean;
  region?: string | null;
}

export interface RouteRecord extends RouteSummary {
  /** O retrato completo (ver lib/library.ts). */
  data: unknown;
}

export type SortBy = "updated" | "created" | "name" | "stops" | "duration" | "distance";
export type GroupBy = "date" | "duration" | "distance" | "region" | "stops" | "routeType" | "none";
export type ViewMode = "thumbnails" | "icons" | "list" | "details";

export type DateBucket = "today" | "yesterday" | "last7Days" | "thisMonth";
export type DurationBucket = "upTo30m" | "from30mTo1h" | "from1hTo2h" | "from2hTo4h" | "over4h";
export type DistanceBucket = "upTo10km" | "from10To30km" | "from30To100km" | "from100To300km" | "over300km";
export type StopsBucket = "none" | "upTo3" | "from4To8" | "over8";

export type GroupKey =
  | { kind: "all" }
  | { kind: "dateBucket"; bucket: DateBucket }
  | { kind: "dateMonth"; year: number; month: number }
  | { kind: "durationBucket"; bucket: DurationBucket }
  | { kind: "distanceBucket"; bucket: DistanceBucket }
  | { kind: "region"; name: string | null }
  | { kind: "stopsBucket"; bucket: StopsBucket }
  | { kind: "routeType"; roundTrip: boolean };

export interface RouteGroup {
  id: string;
  key: GroupKey;
  items: RouteSummary[];
}

export interface ListQuery {
  text?: string;
  onlyFavorites?: boolean;
  /** true = lixeira (rotas excluídas). */
  trash?: boolean;
  roundTrip?: boolean | null;
  minStops?: number | null;
  maxStops?: number | null;
  sort?: SortBy;
  descending?: boolean;
  limit?: number;
  offset?: number;
}

export interface LibraryStats {
  active: number;
  trash: number;
  favorites: number;
  mapsBytes: number;
  reclaimableBytes: number;
  path: string;
}

export interface LibraryInfo {
  dir: string | null;
  defaultDir: string;
  error: string | null;
  stats: LibraryStats | null;
}

export interface OptimizeResult {
  routesRemoved: number;
  mapsRemoved: number;
  bytesFreed: number;
}

export interface ManagerWindowState {
  pinned: boolean;
  maximized: boolean;
  x: number | null;
  y: number | null;
  width: number | null;
  height: number | null;
  groupBy?: GroupBy;
  viewMode?: ViewMode;
}

export const libraryInfo = () => call<LibraryInfo>("library_info");
/** Salva uma rota nova (sem `id`) ou substitui a que já existe. `mapJpegBase64`: a captura do mapa. */
export const librarySave = (input: { id: string | null; meta: RouteMeta; data: unknown; mapJpegBase64: string | null }) =>
  call<RouteSummary>("library_save", { input });
export const libraryList = (query: ListQuery) => call<RouteSummary[]>("library_list", { query });
export const libraryListGrouped = (input: { query: ListQuery; groupBy: GroupBy; nowMs: number; tzOffsetMinutes: number }) =>
  call<RouteGroup[]>("library_list_grouped", { input });
export const libraryRecent = (count: number) => call<RouteSummary[]>("library_recent", { count });
export const libraryGet = (id: string) => call<RouteRecord | null>("library_get", { id });
/** Exclui (false) ou restaura (true): só muda o estado; nada é apagado até "Otimizar". */
export const librarySetEnabled = (id: string, enabled: boolean) => call<boolean>("library_set_enabled", { id, enabled });
export const librarySetMeta = (id: string, nickname: string, favorite: boolean) =>
  call<boolean>("library_set_meta", { id, nickname, favorite });
/** A imagem do mapa salvo (JPEG em base64), ou null. */
export const libraryMap = (id: string) => call<string | null>("library_map", { id });
export const libraryOptimize = () => call<OptimizeResult>("library_optimize");
export const librarySetDir = (path: string) => call<LibraryInfo>("library_set_dir", { path });
export const libraryResetDir = () => call<LibraryInfo>("library_reset_dir");
export const libraryOpenDir = () => call<void>("library_open_dir");
export const libraryGetWindow = () => call<ManagerWindowState>("library_get_window");
export const librarySaveWindow = (window: ManagerWindowState) => call<void>("library_save_window", { window });
/** Preferências guardadas no banco local (computador e celular). */
export const libraryGetValue = (key: "app_settings") => call<string | null>("library_get_value", { key });
export const librarySetValue = (key: "app_settings", value: string) => call<void>("library_set_value", { key, value });
/** Janela "entre X e Y" de cada chegada, em múltiplos de 5 minutos. */
export const arrivalWindows = (arrivalsMs: number[], minutes: number) =>
  call<[number, number][]>("arrival_windows", { arrivalsMs, minutes });
/** Janela do sistema para escolher uma pasta (null = cancelou). */
export const pickDataFolder = () => call<string | null>("pick_data_folder");

// ---------- Atualização pelo GitHub ----------

export interface UpdateInfo {
  tag: string;
  version: string;
  notes: string;
  pageUrl: string;
  assetName: string;
  assetUrl: string;
  size: number;
  sha256: string | null;
}

/** Procura uma versão mais nova nas releases (null = está em dia). Erro = sem conexão ou GitHub fora. */
export const checkUpdate = () => call<UpdateInfo | null>("check_update");

/**
 * Baixa o instalador (conferido) e o abre: no Windows o instalador troca o programa e o app fecha; no
 * Android abre o instalador do sistema. Devolve `false` quando o Android pediu primeiro a permissão
 * de instalar de fonte própria (a pessoa permite e toca em atualizar de novo).
 */
export async function installUpdate(info: UpdateInfo): Promise<boolean> {
  const path = await call<string>("download_update", { info });
  if (isAndroid()) return (await invoke<boolean>("plugin:trip-service|install_apk", { path })) === true;
  await call<void>("launch_installer", { path });
  return true;
}

// ---------- Estatísticas anônimas da viagem (só com o consentimento da pessoa) ----------

/** O que a tela sabe e o motor não: escolhas da interface, previsto por trecho e o aparelho. */
export interface ReportInput {
  extra: {
    stopsPlanned: number;
    roundTrip: boolean;
    hasEnd: boolean;
    restBreaks: number;
    restBreakMinutes: number;
    headingUp: boolean;
  };
  planned: { seconds: number; meters: number | null; dwellSeconds: number; restBreak: boolean }[];
  device: object;
  locale: string;
  appVersion: string;
}

export type ReportOutcome = "sent" | "unavailable" | "tooMany" | "trivial" | "failed";

/** Monta o relatório anônimo da última viagem encerrada (erro "trivial" = viagem pequena demais). */
export const tripReport = (input: ReportInput) => call<Record<string, unknown>>("trip_report", { input });
export const tripReportAvailable = () => call<boolean>("trip_report_available");
export const sendTripReport = (report: Record<string, unknown>, copyTo: string | null) =>
  call<ReportOutcome>("send_trip_report", { report, copyTo });

// ---------- Serviço da viagem (Android) ----------

const isAndroid = () => isTauri() && /Android/i.test(navigator.userAgent);

/** Liga a notificação fixa que mantém a viagem rodando com a tela apagada (só no Android). */
export async function startTripService(title: string, text: string): Promise<void> {
  if (!isAndroid()) return;
  await invoke("plugin:trip-service|start", { title, text }).catch(() => null);
}

/** Troca o texto da notificação fixa (o card da viagem). */
export async function updateTripCard(title: string, text: string): Promise<void> {
  if (!isAndroid()) return;
  await invoke("plugin:trip-service|update", { title, text }).catch(() => null);
}

/** Aviso em destaque (popup): mudança de rota, chegada, próxima parada. */
export async function tripAlert(title: string, text: string): Promise<void> {
  if (!isAndroid()) return;
  await invoke("plugin:trip-service|alert", { title, text }).catch(() => null);
}

/** Notificação interativa com botões para confirmar saída da parada a 1 km. */
export async function tripLeaveAlert(title: string, text: string, yesLabel: string, noLabel: string): Promise<void> {
  if (!isAndroid()) return;
  await invoke("plugin:trip-service|leave_alert", { title, text, yesLabel, noLabel }).catch(() => null);
}

/** Remove a notificação de saída da parada quando respondida no app. */
export async function dismissLeaveAlert(): Promise<void> {
  if (!isAndroid()) return;
  await invoke("plugin:trip-service|dismiss_leave_alert").catch(() => null);
}

/** Controla tela sempre acesa e brilho máximo (somente quando em viagem). */
export async function setTripScreenMode(keepAwake: boolean, highBrightness: boolean, brightness: number): Promise<void> {
  if (!isAndroid()) return;
  await invoke("plugin:trip-service|set_screen_mode", { keepAwake, highBrightness, brightness }).catch(() => null);
}

/** Lê URL compartilhada/intent recebida no Android (ACTION_VIEW ou ACTION_SEND). */
export async function takeAndroidSharedUrl(): Promise<string | null> {
  if (!isAndroid()) return null;
  return invoke<string | null>("plugin:trip-service|take_shared_url").catch(() => null);
}

/** Lê decisão pendente tomada na notificação interativa do Android. */
export async function takeAndroidLeaveDecision(): Promise<boolean | null> {
  if (!isAndroid()) return null;
  return invoke<boolean | null>("plugin:trip-service|take_leave_decision").catch(() => null);
}

/** Confere no Android 12+ se o domínio rotas.arqueirover.de está autorizado em "Abrir por padrão". */
export async function androidLinkHandlingEnabled(): Promise<boolean> {
  if (!isAndroid()) return true;
  try {
    return (await invoke<boolean>("plugin:trip-service|link_handling_enabled")) === true;
  } catch {
    return false;
  }
}

/** Abre as configurações do Android ("Abrir por padrão") para autorizar links rotas.arqueirover.de. */
export async function openAndroidLinkSettings(): Promise<void> {
  if (!isAndroid()) return;
  await invoke("plugin:trip-service|open_link_settings").catch(() => null);
}

/** Pede a permissão de notificações (Android 13+). Fora do Android não há o que pedir. */
export async function requestNotificationPermission(): Promise<boolean> {
  if (!isAndroid()) return false;
  try {
    return (await invoke<boolean>("plugin:trip-service|notification_permission")) === true;
  } catch {
    return false;
  }
}

/** O app roda no Android (onde existem as notificações da viagem)? */
export const notificationsAvailable = (): boolean => isAndroid();

export async function stopTripService(): Promise<void> {
  if (!isAndroid()) return;
  await invoke("plugin:trip-service|stop").catch(() => null);
}

// ---------- Viagem ----------

export type TripStatus = "running" | "paused" | "arrived" | "finished";

export interface TripLeg {
  /** [lng, lat] */
  line: [number, number][];
  seconds: number;
  meters: number;
  /** Sem a rota pelas ruas: a linha é só a reta entre os pontos (não dá para saber se saiu da rota). */
  straight?: boolean;
}

export interface TripPlace {
  id: string;
  lat: number;
  lng: number;
  dwellMinutes: number;
}

export interface TripSetup {
  /** Paradas que faltam, na ordem da visita. */
  stops: TripPlace[];
  /** Ponto final (o início em ida e volta), ou null. */
  finalPlace: TripPlace | null;
  /** Um trecho por destino: as paradas e depois o ponto final. */
  legs: TripLeg[];
  baseline: { seconds: number; arriveAt: number; meters: number } | null;
  startedAt: number;
}

/** Uma mudança de rota feita no meio da viagem: um aditivo ao previsto. */
export interface RouteChange {
  added: number;
  removed: number;
  deltaSeconds: number;
  deltaMeters: number;
}

export interface TripSummary {
  plannedSeconds: number | null;
  actualSeconds: number;
  plannedArriveAt: number | null;
  arrivedAt: number;
  plannedMeters: number | null;
  actualMeters: number;
  stoppedSeconds: number;
  averageKmh: number | null;
  stopsDone: number;
  /** Mudanças de rota feitas durante a viagem, na ordem. */
  changes: RouteChange[];
  /** O previsto já somado das mudanças (igual ao previsto quando não houve nenhuma). */
  adjustedPlannedSeconds: number | null;
  adjustedPlannedMeters: number | null;
  adjustedPlannedArriveAt: number | null;
}

export interface TripUpdate {
  status: TripStatus;
  targetId: string | null;
  targetDistanceM: number | null;
  /** [lng, lat] */
  position: [number, number];
  heading: number | null;
  remainingMeters: number;
  remainingSeconds: number;
  /** O que falta só até o próximo destino. */
  targetMeters: number;
  targetSeconds: number;
  reroutes: number;
  remainingLine: [number, number][];
  offRoute: boolean;
  reroute: boolean;
  arrived: { id: string; last: boolean } | null;
  /** Perguntar "Seguindo para a próxima parada?". */
  leavePrompt: boolean;
  doneIds: string[];
  summary: TripSummary | null;
  traveledMeters: number;
  elapsedSeconds: number;
  speedKmh: number | null;
}

export interface Fix {
  lat: number;
  lng: number;
  accuracy: number;
  at: number;
  heading?: number | null;
}

export const tripStart = (setup: TripSetup) => call<void>("trip_start", { setup });
export const tripFix = (fix: Fix) => call<TripUpdate>("trip_fix", { fix });
export const tripSetRoute = (legs: TripLeg[]) => call<void>("trip_set_route", { legs });
/** A pessoa mudou as paradas no meio da viagem: troca o que falta. Devolve os ids pendentes, na ordem. */
export const tripReplace = (stops: TripPlace[], finalPlace: TripPlace | null, legs: TripLeg[], doneIds: string[]) =>
  call<string[]>("trip_replace", { stops, finalPlace, legs, doneIds });
export const tripPause = (at: number) => call<void>("trip_pause", { at });
export const tripResume = (at: number) => call<void>("trip_resume", { at });
export const tripAnswerLeave = (yes: boolean, at: number) => call<void>("trip_answer_leave", { yes, at });
export const tripFinish = (at: number) => call<TripSummary>("trip_finish", { at });
