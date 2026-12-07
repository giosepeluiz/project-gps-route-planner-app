import { useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { ActionsBlock } from "./components/ActionsBlock";
import type { AiState } from "./components/AiComment";
import { BreakDialog, type LegOption } from "./components/BreakDialog";
import { MapView, type MapPoint } from "./components/MapView";
import { StartEndBlock } from "./components/StartEndBlock";
import { StopsBlock } from "./components/StopsBlock";
import { SummaryBlock } from "./components/SummaryBlock";
import { TitleBar, type ToolbarAction } from "./components/TitleBar";
import { GearIcon, HelpIcon, LinkIcon, PlayIcon, PlusIcon } from "./components/icons";
import { MESSAGES } from "./i18n";
import { resolveLocale } from "./i18n/locale";
import { loadSettings, normalizeSettings, saveSettings, SETTINGS_KEY, type Settings } from "./lib/settings";
import { setFontSize } from "./lib/ui-scale";
import { SettingsDialog } from "./components/SettingsDialog";
import { AboutDialog } from "./components/AboutDialog";
import { Tour, type TourStep } from "./components/Tour";
import { PlacePopup } from "./components/PlacePopup";
import { TripBar } from "./components/TripBar";
import { ResumeDialog } from "./components/ResumeDialog";
import { LeaveStopDialog, TripWarningDialog } from "./components/TripDialogs";
import { TripStatsDialog } from "./components/TripStatsDialog";
import { MapButtons } from "./components/MapButtons";
import { ConfirmDialog } from "./components/ConfirmDialog";
import { NewRouteDialog } from "./components/NewRouteDialog";
import { UpdateDialog } from "./components/UpdateDialog";
import { RecentRoutes } from "./components/RecentRoutes";
import { RouteManager } from "./components/RouteManager";
import { PrivacyConsentDialog, SaveRouteDialog, UnsavedDialog } from "./components/SaveDialogs";
import { defaultRouteNickname, hasContent, metaOf, routeSignature, snapshotOf, type RouteSnapshot } from "./lib/library";
import { collectDevice } from "./lib/device-info";
import { useTrip } from "./lib/use-trip";
import { useCompact } from "./lib/use-compact";
import { routeText } from "./lib/route-text";
import { SIM_SPEED_KMH } from "./lib/trip-sim";
import { pendingIds } from "./lib/trip";
import { departureReport, finalReport, reportFileName } from "./lib/report";
import { Hud } from "./components/Hud";
import type { BlockFrame } from "./components/Block";
import type { BlockId } from "./lib/settings";
import {
  EngineError,
  ReorderRefused,
  aiParsePlaces,
  aiReview,
  deviceLocation,
  saveReport,
  startTripService,
  stopTripService,
  checkUpdate,
  libraryGet,
  libraryGetWindow,
  libraryInfo,
  libraryMap,
  libraryRecent,
  librarySave,
  librarySaveWindow,
  updateTripCard,
  tripAlert,
  tripLeaveAlert,
  setTripScreenMode,
  takeAndroidSharedUrl,
  takeAndroidLeaveDecision,
  tripReport,
  requestNotificationPermission,
  notificationsAvailable,
  googleMapsLinks,
  LocationFailure,
  judgeSuggestion,
  locksFromSuggestion,
  normalizeBreaks,
  reorderRows,
  areaLabel,
  planRoute,
  resolvePlace,
  reversePlace,
  serviceStatus,
  sharedRoutePath,
  parseSharedRoute,
  parseSharedUrl,
  libraryGetValue,
  librarySetValue,
  takePendingUrls,
  type LatLng,
  type ManagerWindowState,
  type PlanResponse,
  type LibraryInfo,
  type RouteLeg,
  type RouteSummary,
  type Suggestion,
  type UpdateInfo,
} from "./lib/engine";
import { isTauri } from "@tauri-apps/api/core";
import { formatDuration, formatKm, formatLatLng, formatTime, toLocalInputValue } from "./lib/format";
import { legColor } from "./lib/leg-colors";
import { currentPlatform, hasCustomTitleBar } from "./lib/platform";
import {
  MAX_STOPS,
  SHARE_ORIGIN,
  applyOrder,
  distanceMeters,
  hasFinalLeg,
  newId,
  rowsOf,
  isDuplicate,
  EMPTY_ROUTE,
  forgetStoredRoute,
  loadRoute,
  withDefaultPlaces,
  onlyDefaultPlaces,
  makePlace,
  removeStop,
  requestKey,
  saveRoute,
  toSharedRoute,
  routeFromShared,
  sharedPathOf,
  isSharedRouteUrl,
  extractRotasDomainUrlFromDrop,
  toggleLock,
  buildRequest,
  type Place,
  type RouteState,
} from "./lib/route";

/**
 * A tela do site (docs/DESIGN.md, seção 2): mapa inteiro, Início e fim, Paradas
 * e Abrir e compartilhar à direita, Resumo embaixo à esquerda.
 */
const TOUR_KEY = "rotas:tour";
const TRIP_WARNING_KEY = "rotas:trip-warning";

export function App() {
  const platform = useMemo(currentPlatform, []);
  // Preferências guardadas (idioma, tema, tamanho do texto, permanência padrão).
  const [settings, setSettings] = useState<Settings>(loadSettings);
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [aboutOpen, setAboutOpen] = useState(false);
  const [tripWarning, setTripWarning] = useState(false);
  // Abriu com uma rota guardada: pergunta se continua ou começa do zero.
  const [resumeAsk, setResumeAsk] = useState(() => {
    const saved = loadRoute();
    const preferences = loadSettings();
    return !onlyDefaultPlaces(saved, preferences.defaultStart, preferences.defaultEnd) && (saved.start !== null || saved.stops.length > 0);
  });
  const [tripStarting, setTripStarting] = useState(false);
  const [reporting, setReporting] = useState(false);
  /** "Parada X concluída": aparece deslizando na faixa da viagem por alguns segundos. */
  const [achieved, setAchieved] = useState<string | null>(null);
  const achievedTimer = useRef<ReturnType<typeof setTimeout>>(undefined);
  const [engineVersion, setEngineVersion] = useState("");
  const captureMap = useRef<(() => Promise<string | null>) | null>(null);
  // O tutorial abre sozinho na primeira vez; as Configurações mostram de novo.
  const [tourOpen, setTourOpen] = useState(() => localStorage.getItem(TOUR_KEY) === null);
  const locale = useMemo(() => resolveLocale(settings.language, navigator.languages), [settings.language]);
  const t = MESSAGES[locale];

  const [route, setRoute] = useState<RouteState>(loadRoute);
  const [plan, setPlan] = useState<PlanResponse | null>(null);
  const [calculating, setCalculating] = useState(false);
  const [failed, setFailed] = useState<string | null>(null);
  const [busy, setBusy] = useState<"start" | "end" | "stop" | null>(null);
  const [toast, setToast] = useState<{ message: string; undo?: () => void } | null>(null);
  /** Balão do clique no mapa: local, trecho ou pino da rota. */
  const [info, setInfo] = useState<{ lat: number; lng: number; placeId?: string; leg?: number; address?: string | null } | null>(null);
  const [breakDialog, setBreakDialog] = useState(false);
  const [newRouteAsk, setNewRouteAsk] = useState(false);
  const [mapOffCenter, setMapOffCenter] = useState(false);
  const [recenterNonce, setRecenterNonce] = useState(0);
  const [linkDropActive, setLinkDropActive] = useState(false);
  const internalDragRef = useRef(false);
  /** Versão nova achada nas releases do GitHub (a caixa "Nova versão" mostra as notas). */
  const [updateInfo, setUpdateInfo] = useState<UpdateInfo | null>(null);

  // ---------- Rotas salvas (computador): banco local e pasta saved_maps ----------
  const phoneUi = useCompact();
  const [sheetOpen, setSheetOpen] = useState(false);
  const [managerOpen, setManagerOpen] = useState(false);
  const [managerWin, setManagerWin] = useState<ManagerWindowState>({
    pinned: false,
    maximized: false,
    x: null,
    y: null,
    width: null,
    height: null,
    groupBy: "date",
    viewMode: "thumbnails",
  });
  const managerWinRef = useRef(managerWin);
  managerWinRef.current = managerWin;
  const managerWinDirtyRef = useRef(false);
  const updateManagerWin = useCallback((next: ManagerWindowState) => {
    managerWinDirtyRef.current = true;
    managerWinRef.current = next;
    setManagerWin(next);
  }, []);
  const [recent, setRecent] = useState<RouteSummary[]>([]);
  const [libInfo, setLibInfo] = useState<LibraryInfo | null>(null);
  /** A rota salva que está aberta, e como a tela estava quando foi salva/aberta. */
  const [savedId, setSavedId] = useState<string | null>(null);
  const [savedSig, setSavedSig] = useState<string | null>(null);
  const [savedName, setSavedName] = useState("");
  const [savedFavorite, setSavedFavorite] = useState(false);
  const [consentAsk, setConsentAsk] = useState(false);
  const [saveOpen, setSaveOpen] = useState(false);
  const [saving, setSaving] = useState(false);
  const [unsaved, setUnsaved] = useState<{ next: () => void } | null>(null);
  const afterSave = useRef<(() => void) | null>(null);
  /** Ao abrir uma rota salva já com traçado, o plano vem do banco; se faltavam as ruas, busca sem marcar alteração. */
  const skipPlanKey = useRef<string | null>(null);
  const loadedPlan = useRef<PlanResponse | null>(null);
  const repairSavedRef = useRef<{ id: string; keepAi: boolean } | null>(null);
  const [replanNonce, setReplanNonce] = useState(0);
  const [suggestions, setSuggestions] = useState(false);
  const [aiEnabled, setAiEnabled] = useState(false);
  const [ai, setAi] = useState<AiState | null>(null);
  const [locating, setLocating] = useState<"start" | "end" | null>(null);
  const toastTimer = useRef<ReturnType<typeof setTimeout>>(undefined);

  const say = useCallback((message: string, undo?: () => void) => {
    setToast({ message, undo });
    clearTimeout(toastTimer.current);
    toastTimer.current = setTimeout(() => setToast(null), 4000);
  }, []);

  // Tema, idioma e título.
  useEffect(() => {
    document.documentElement.lang = locale;
    document.title = t.app.title;
    // A janela do computador também ganha o nome no idioma escolhido (o celular usa o nome do sistema).
    if (isTauri() && !/Android/i.test(navigator.userAgent)) {
      void import("@tauri-apps/api/window")
        .then(({ getCurrentWindow }) => getCurrentWindow().setTitle(t.app.title))
        .catch(() => null);
    }
    const dark = window.matchMedia("(prefers-color-scheme: dark)");
    const apply = () => {
      const isDark = settings.theme === "system" ? dark.matches : settings.theme === "dark";
      document.documentElement.setAttribute("data-theme", isDark ? "dark" : "light");
    };
    apply();
    dark.addEventListener("change", apply);
    if (platform === "windows") document.documentElement.setAttribute("data-mica", "");
    return () => dark.removeEventListener("change", apply);
  }, [locale, platform, settings.theme, t]);

  // As preferências ficam no localStorage e também no banco local (computador e celular): se o
  // armazenamento da tela for limpo, voltam do banco. Só grava no banco depois de consultá-lo.
  const [settingsLoaded, setSettingsLoaded] = useState(() => !isTauri());
  const hadStoredSettings = useRef(localStorage.getItem(SETTINGS_KEY) !== null);
  useEffect(() => {
    if (!isTauri()) return;
    void libraryGetValue("app_settings")
      .then((text) => {
        if (text && !hadStoredSettings.current) setSettings(normalizeSettings(JSON.parse(text)));
      })
      .catch(() => null)
      .finally(() => setSettingsLoaded(true));
  }, []);

  useEffect(() => {
    saveSettings(settings);
    setFontSize(settings.fontSize);
    if (settingsLoaded && isTauri()) void librarySetValue("app_settings", JSON.stringify(settings)).catch(() => null);
  }, [settings, settingsLoaded]);

  // Saída e chegada padrão: entram sozinhas numa rota ainda sem paradas (e continuam editáveis).
  const { defaultStart, defaultEnd } = settings;
  useEffect(() => {
    setRoute((r) => (r.stops.length > 0 ? r : withDefaultPlaces(r, defaultStart, defaultEnd)));
  }, [defaultStart, defaultEnd]);
  const freshRoute = useCallback(
    (): RouteState => withDefaultPlaces({ ...EMPTY_ROUTE }, defaultStart, defaultEnd),
    [defaultStart, defaultEnd],
  );

  useEffect(() => {
    serviceStatus()
      .then((s) => {
        // Com a chave da própria pessoa a TomTom responde; sem ela, o servidor do site.
        setSuggestions(true);
        // Com a chave da própria máquina (desenvolvimento) ou, sem ela, a IA do servidor do site.
        setAiEnabled(true);
        setEngineVersion(s.engineVersion);
      })
      .catch(() => setSuggestions(true));
  }, []);

  // Viagem encerrada (sozinha ou à mão): a rota sai do armazenamento e não volta a ser guardada
  // enquanto as estatísticas estão abertas (a tela continua como está).
  const endedRef = useRef(false);
  useEffect(() => {
    if (!endedRef.current) saveRoute(route);
  }, [route]);

  /** Durante a viagem nada muda a ordem das paradas por conta própria. */
  const tripLockRef = useRef(false);

  // Recalcula quando muda o que afeta o resultado (a ordem da lista não conta).
  const key = useMemo(() => requestKey(route), [route]);
  useEffect(() => {
    const request = buildRequest(route);
    if (skipPlanKey.current !== null && key !== null) {
      if (key === skipPlanKey.current) {
        setCalculating(false);
        return;
      }
      skipPlanKey.current = null; // a pessoa mexeu: daqui em diante calcula normalmente
    }
    if (!key || !request) {
      repairSavedRef.current = null;
      setPlan(null);
      setFailed(null);
      setCalculating(false);
      return;
    }
    const repairing = repairSavedRef.current;
    const effectiveRequest = repairing
      ? { ...request, locks: Object.fromEntries(route.stops.map((s, i) => [s.id, i])) }
      : request;
    let cancelled = false;
    setCalculating(true);
    const timer = setTimeout(() => {
      planRoute(effectiveRequest)
        .then((result) => {
          if (cancelled) return;
          repairSavedRef.current = null;
          const finalResult = repairing ? { ...result, lockedCount: Object.keys(route.locks).length } : result;
          if (repairing?.keepAi) loadedPlan.current = finalResult;
          setPlan(finalResult);
          setFailed(null);
          // A lista se reorganiza sozinha na melhor ordem (menos durante a viagem ou ao restaurar rota salva).
          if (tripLockRef.current || repairing) return;
          setRoute((r) => {
            const stops = applyOrder(r.stops, finalResult.order);
            const same = stops.every((s, i) => s === r.stops[i]);
            return same ? r : { ...r, stops };
          });
        })
        .catch((e: unknown) => {
          if (cancelled) return;
          repairSavedRef.current = null;
          if (!repairing) {
            setPlan(null);
            setFailed(e instanceof EngineError && e.kind === "noRoute" ? t.stops.noRoute(null, null) : t.summary.sourceFailed);
          }
        })
        .finally(() => !cancelled && setCalculating(false));
    }, 250);
    return () => {
      cancelled = true;
      clearTimeout(timer);
    };
    // `route` entra só pela chave: reordenar a lista não pode disparar outro cálculo.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [key, replanNonce, t]);

  // ---------- Locais ----------

  /** Nome para um ponto: o que o serviço devolveu, senão a zona, senão as coordenadas. */
  const nameFor = useCallback(
    async (lat: number, lng: number, given: string | null, fromCoords: boolean): Promise<string> => {
      if (given) return given;
      try {
        const found = fromCoords ? await areaLabel(lat, lng) : await reversePlace(lat, lng);
        if (found) return found.label;
      } catch {
        /* sem nome: vale as coordenadas */
      }
      return formatLatLng(lat, lng);
    },
    [],
  );

  const addStopAt = useCallback(
    (place: Place, withUndo = false) => {
      setRoute((r) => {
        if (r.stops.length >= MAX_STOPS) {
          say(t.stops.limit(MAX_STOPS));
          return r;
        }
        const others = [...(r.start ? [r.start] : []), ...(r.end ? [r.end] : []), ...r.stops];
        if (isDuplicate(place, others)) {
          say(t.stops.duplicate);
          return r;
        }
        const withDwell = place.dwellMinutes > 0 ? place : { ...place, dwellMinutes: settings.defaultDwellMinutes };
        if (withUndo) say(t.stops.added, () => setRoute((cur) => removeStop(cur, withDwell.id)));
        return { ...r, stops: [...r.stops, withDwell] };
      });
    },
    [say, settings.defaultDwellMinutes, t],
  );

  const place = useCallback(
    (target: "start" | "end" | "stop", p: Place) => {
      if (target === "stop") addStopAt(p);
      else setRoute((r) => ({ ...r, [target]: p }));
    },
    [addStopAt],
  );

  /** Parada com várias frases ("farmácia perto do Colombo e depois Belém"): a IA só separa o texto em buscas. */
  const addFromPhrase = useCallback(
    async (text: string) => {
      const parsed = await aiParsePlaces(text);
      const queries = parsed.places.filter((q) => q.toLowerCase() !== text.toLowerCase());
      if (queries.length === 0) {
        say(t.stops.notFound);
        return;
      }
      const missing: string[] = [];
      let added = 0;
      for (const query of queries) {
        const found = await resolvePlace(query);
        if (!found) {
          missing.push(query);
          continue;
        }
        addStopAt(makePlace(found, await nameFor(found.lat, found.lng, found.label, found.source === "coords")));
        added += 1;
      }
      if (added > 0) say(t.ai.added(t.ai.tiers[parsed.tier].toLowerCase(), t.common.stops(added)));
      if (missing.length > 0) say(added > 0 ? t.stops.notFoundList(missing.join("; ")) : t.stops.notFound);
    },
    [addStopAt, nameFor, say, t],
  );

  /** Abre uma rota que veio de um link (rotas.arqueirover.de, rotas:// ou routes://). */
  const lastOpenedUrlRef = useRef<{ url: string; at: number }>({ url: "", at: 0 });
  const openSharedUrl = useCallback(
    async (url: string) => {
      const clean = url.trim();
      if (!clean) return;
      const now = Date.now();
      if (lastOpenedUrlRef.current.url === clean && now - lastOpenedUrlRef.current.at < 2000) return;
      lastOpenedUrlRef.current = { url: clean, at: now };

      try {
        const shared = isTauri()
          ? await parseSharedUrl(clean)
          : await (async () => {
              const parts = sharedPathOf(clean);
              return parts ? parseSharedRoute(parts.pathname, parts.search) : null;
            })();
        if (!shared) {
          say(t.mobile.plusLinkInvalid);
          return;
        }
        const points: LatLng[] = [
          shared.start,
          ...shared.items.flatMap((i) => (i.kind === "stop" ? [i] : [])),
          ...(typeof shared.end === "object" ? [shared.end.point] : []),
        ];
        const labels = await Promise.all(points.map((p) => nameFor(p.lat, p.lng, null, false)));
        repairSavedRef.current = null;
        skipPlanKey.current = null;
        setRoute(routeFromShared(shared, labels));
        setSavedId(null);
        setSavedSig(null);
        setManagerOpen(false);
        setResumeAsk(false);
        say(t.actions.opened);
      } catch {
        say(t.actions.copyFailed);
      }
    },
    [nameFor, say, t],
  );

  const submitText = useCallback(
    async (target: "start" | "end" | "stop", text: string) => {
      if (isSharedRouteUrl(text)) {
        await openSharedUrl(text);
        return;
      }
      setBusy(target);
      try {
        const hit = await resolvePlace(text);
        if (!hit) {
          if (target === "stop" && aiEnabled) await addFromPhrase(text);
          else say(t.stops.notFound);
          return;
        }
        const label = await nameFor(hit.lat, hit.lng, hit.label, hit.source === "coords");
        place(target, makePlace(hit, label));
      } catch {
        say(t.stops.notFound);
      } finally {
        setBusy(null);
      }
    },
    [addFromPhrase, aiEnabled, nameFor, openSharedUrl, place, say, t],
  );

  /** Início ou fim pela localização do aparelho; o rótulo vira o endereço quando chegar. */
  const locateMe = useCallback(
    (which: "start" | "end") => {
      setLocating(which);
      deviceLocation()
        .then(({ lat, lng }) => nameFor(lat, lng, null, false).then((label) => place(which, makePlace({ lat, lng }, label))))
        .catch((error: unknown) => {
          const failure = error instanceof LocationFailure ? error : null;
          const text = failure?.kind === "unsupported" ? t.gps.unsupported : failure?.kind === "denied" ? t.gps.denied : t.gps.failed;
          // Em desenvolvimento, o detalhe técnico ajuda a achar a causa.
          say(import.meta.env.DEV && failure ? `${text} (${failure.message})` : text);
        })
        .finally(() => setLocating(null));
    },
    [nameFor, place, say, t],
  );

  const pickSuggestion = useCallback(
    (target: "start" | "end" | "stop", s: Suggestion) => place(target, makePlace(s, s.label)),
    [place],
  );

  const addAtPoint = useCallback(
    async (lat: number, lng: number) => {
      const label = await nameFor(lat, lng, null, false);
      setInfo(null);
      addStopAt(makePlace({ lat, lng }, label), true);
    },
    [addStopAt, nameFor],
  );

  // ---------- Balão do clique no mapa ----------

  const openInfo = useCallback(
    (lat: number, lng: number, placeId?: string) => {
      setInfo({ lat, lng, placeId });
      void reversePlace(lat, lng)
        .then((found) => found?.label ?? null)
        .catch(() => null)
        .then((address) =>
          setInfo((cur) => (cur && cur.lat === lat && cur.lng === lng && cur.leg === undefined ? { ...cur, address } : cur)),
        );
    },
    [],
  );

  // ---------- Comentário da IA ----------

  // Opcional e nunca bloqueante: a IA comenta a ordem que o algoritmo já escolheu.
  // Uma sugestão só vira botão depois de conferida com os tempos reais.
  const routeRef = useRef(route);
  routeRef.current = route;

  // ---------- Viagem ----------

  /** Avisos em destaque: ligados nas Configurações e só com o app fora da tela. */
  const notify = settings.notifications;
  const notifyOn = notificationsAvailable() && notify.enabled;
  const alertAllowed = () => notifyOn && notify.alerts && document.visibilityState !== "visible";

  const tripHook = useTrip(routeRef, {
    onArrive: (id, last) => {
      const arrivedName = routeRef.current.stops.find((s) => s.id === id)?.label ?? "";
      if (alertAllowed()) {
        if (last) void tripAlert(t.mobile.notifyFinished, t.mobile.notifyFinishedText);
        else void tripAlert(t.mobile.notifyArrived(arrivedName), t.mobile.notifyArrivedText);
      }
      if (last) return;
      setRoute((r) => (r.done.includes(id) ? r : { ...r, done: [...r.done, id] }));
      const label = routeRef.current.stops.find((s) => s.id === id)?.label ?? "";
      setAchieved(label || t.trip.stopDone);
      clearTimeout(achievedTimer.current);
      achievedTimer.current = setTimeout(() => setAchieved(null), 4500);
    },
    onGpsLost: () => say(t.trip.gpsLost),
  });
  const { trip } = tripHook;
  const tripActive = trip !== null && trip.summary === null;
  tripLockRef.current = tripActive;
  endedRef.current = trip?.summary != null;
  useEffect(() => {
    if (trip?.summary) forgetStoredRoute();
    if (!tripActive) setMapOffCenter(false);
  }, [trip?.summary, tripActive]);

  // Adaptação igual à versão web: parado por ~8 s (não só freando), sai da navegação 3D e abre
  // suavemente a visão geral 2D; assim que volta a andar (~8 km/h ou mais), retorna suavemente ao 3D.
  const [stoppedLong, setStoppedLong] = useState(false);
  const stillTimer = useRef<ReturnType<typeof setTimeout>>(undefined);
  const speedForCamera = trip?.update?.speedKmh ?? null;
  const cameraStatus = trip?.update?.status;
  useEffect(() => {
    if (!tripActive || cameraStatus !== "running") {
      clearTimeout(stillTimer.current);
      setStoppedLong(cameraStatus === "arrived");
      return;
    }
    if (speedForCamera !== null && speedForCamera < 3.6) {
      if (stillTimer.current === undefined) {
        stillTimer.current = setTimeout(() => {
          stillTimer.current = undefined;
          setStoppedLong(true);
        }, 8_000);
      }
      return;
    }
    if (speedForCamera === null || speedForCamera >= 8) {
      clearTimeout(stillTimer.current);
      stillTimer.current = undefined;
      setStoppedLong(false);
    }
  }, [speedForCamera, cameraStatus, tripActive]);
  useEffect(() => () => clearTimeout(stillTimer.current), []);

  // "Em movimento": velocidade de 8 km/h ou mais nos últimos 8 s (usado para recolher a gaveta no celular).
  const [moving, setMoving] = useState(false);
  const movingTimer = useRef<ReturnType<typeof setTimeout>>(undefined);
  const speedNow = trip?.update?.speedKmh ?? 0;
  useEffect(() => {
    if (!tripActive) {
      clearTimeout(movingTimer.current);
      setMoving(false);
      return;
    }
    if (speedNow >= 8) {
      setMoving(true);
      clearTimeout(movingTimer.current);
      movingTimer.current = setTimeout(() => setMoving(false), 8_000);
    }
  }, [speedNow, tripActive, trip?.update]);

  // Tela acesa (sem hibernar/apagar) e brilho alto: ativos exclusivamente durante o modo viagem.
  useEffect(() => {
    const keepAwake = tripActive && settings.tripScreen.keepAwake;
    const highBright = tripActive && settings.tripScreen.highBrightness;
    void setTripScreenMode(keepAwake, highBright, settings.tripScreen.brightness);

    let wakeSentinel: WakeLockSentinel | null = null;
    let disposed = false;
    const acquireWakeLock = async () => {
      if (!keepAwake || disposed || typeof navigator === "undefined" || !("wakeLock" in navigator)) return;
      try {
        wakeSentinel = await navigator.wakeLock.request("screen");
      } catch {
        // navegador sem suporte ou guia oculta
      }
    };
    void acquireWakeLock();
    const onVis = () => {
      if (document.visibilityState === "visible" && keepAwake) void acquireWakeLock();
    };
    document.addEventListener("visibilitychange", onVis);
    return () => {
      disposed = true;
      document.removeEventListener("visibilitychange", onVis);
      void wakeSentinel?.release().catch(() => null);
      if (!tripActive) void setTripScreenMode(false, false, 0);
    };
  }, [tripActive, settings.tripScreen.keepAwake, settings.tripScreen.highBrightness, settings.tripScreen.brightness]);
  useEffect(() => () => void setTripScreenMode(false, false, 0), []);

  // Ao começar a viagem todas as paradas ficam travadas na ordem em que estão (as novas entram
  // travadas no fim); ao terminar, voltam as travas que a pessoa tinha. Só ela muda a ordem.
  const locksBeforeTrip = useRef<Record<string, number> | null>(null);
  useEffect(() => {
    if (tripActive) {
      if (locksBeforeTrip.current === null) locksBeforeTrip.current = routeRef.current.locks;
      setRoute((r) => {
        const locks = Object.fromEntries(r.stops.map((s, i) => [s.id, i]));
        return JSON.stringify(locks) === JSON.stringify(r.locks) ? r : { ...r, locks };
      });
    } else if (locksBeforeTrip.current !== null) {
      const saved = locksBeforeTrip.current;
      locksBeforeTrip.current = null;
      setRoute((r) => ({
        ...r,
        locks: Object.fromEntries(
          Object.keys(saved)
            .map((id) => [id, r.stops.findIndex((s) => s.id === id)] as const)
            .filter(([, index]) => index >= 0),
        ),
      }));
    }
  }, [tripActive, route.stops]);

  // Concluir, excluir, incluir ou mover uma parada no meio da viagem recalcula o que falta.
  const pendingKey = useMemo(() => pendingIds(route).join("|"), [route]);
  const { resync } = tripHook;
  useEffect(() => {
    if (!tripActive) return;
    const timer = setTimeout(() => void resync(), 400);
    return () => clearTimeout(timer);
  }, [pendingKey, tripActive, resync]);

  /** Na viagem, o mapa recebe os trechos pendentes completos e o MapView corta o ativo suavemente a 60 qps. */
  const tripLegs = useMemo<RouteLeg[] | null>(() => {
    if (!trip || trip.summary || trip.legs.length === 0 || !trip.update) return null;
    const { update } = trip;
    const first = trip.targets.indexOf(update.targetId ?? "");
    if (first < 0) return null;
    return trip.legs.map((leg, i) => (i < first ? { ...leg, coordinates: [] } : leg));
  }, [trip]);

  /** Cores e tempos de cada trecho exibidos nas pílulas do traço. */
  const mapLegColors = useMemo<string[] | undefined>(() => {
    if (!tripLegs || !trip) return undefined;
    return trip.targets.map((id) => {
      const idx = route.stops.findIndex((s) => s.id === id);
      return legColor(idx >= 0 ? idx : route.stops.length);
    });
  }, [tripLegs, trip, route.stops]);

  const mapLegDurations = useMemo<number[] | undefined>(() => {
    if (tripLegs) return tripLegs.map((l) => l.seconds);
    return plan?.legSeconds;
  }, [tripLegs, plan?.legSeconds]);

  /** Direção da viagem para cima (bússola). */
  const [headingUp, setHeadingUp] = useState(true);
  // Android: com a viagem em andamento, a notificação fixa mantém o app vivo com a tela apagada.
  useEffect(() => {
    if (tripActive) void startTripService(t.trip.running, t.app.title);
    else void stopTripService();
    return () => void stopTripService();
  }, [tripActive, t.trip.running, t.app.title]);

  // Card fixo da notificação: próxima parada, chegada, tempo e distância (se a pessoa ligou).
  const upd = trip?.update ?? null;
  const labels = useMemo(() => new Map([route.start, ...route.stops, route.end].filter((p): p is Place => !!p).map((p) => [p.id, p.label])), [route.start, route.stops, route.end]);
  const cardTitle = !upd
    ? t.mobile.notifyGeneric
    : upd.status === "paused"
      ? t.trip.paused
      : upd.status === "arrived"
        ? t.trip.arrived(labels.get(trip?.arrivedId ?? "") ?? "")
        : t.mobile.notifyNext(labels.get(upd.targetId ?? "") ?? "");
  const cardText = !upd
    ? ""
    : upd.status === "arrived"
      ? upd.targetId
        ? `${t.mobile.notifyNext(labels.get(upd.targetId) ?? "")} · ${t.trip.arrivedHint}`
        : t.trip.arrivedHint
      : t.mobile.notifyInfo(formatTime(new Date(Date.now() + upd.targetSeconds * 1000)), formatDuration(upd.targetSeconds), formatKm(upd.targetMeters));
  const lastCard = useRef({ at: 0, key: "" });
  const cardTimer = useRef<ReturnType<typeof setTimeout>>(undefined);
  useEffect(() => {
    if (!tripActive) return;
    const showCard = notifyOn && notify.card;
    const title = showCard ? cardTitle : t.mobile.notifyGeneric;
    const text = showCard ? cardText : "";
    const key = `${title}|${text}`;
    if (key === lastCard.current.key) return;
    const send = () => {
      lastCard.current = { at: Date.now(), key };
      void updateTripCard(title, text);
    };
    clearTimeout(cardTimer.current);
    // No máximo uma atualização a cada 5 s (o texto muda a cada poucas dezenas de metros).
    const wait = Math.max(0, 5000 - (Date.now() - lastCard.current.at));
    if (wait === 0) send();
    else cardTimer.current = setTimeout(send, wait);
    return () => clearTimeout(cardTimer.current);
  }, [tripActive, notifyOn, notify.card, cardTitle, cardText, t.mobile.notifyGeneric]);
  useEffect(() => {
    if (!tripActive) lastCard.current = { at: 0, key: "" };
  }, [tripActive]);

  // Avisos: próxima parada (o destino mudou e a viagem segue) e rota recalculada por desvio.
  const prevTarget = useRef<string | null>(null);
  const prevReroutes = useRef(0);
  useEffect(() => {
    if (!tripActive || !upd) {
      prevTarget.current = null;
      prevReroutes.current = 0;
      return;
    }
    if (upd.status === "running" && upd.targetId && prevTarget.current && prevTarget.current !== upd.targetId && alertAllowed()) {
      void tripAlert(t.mobile.notifyHeading(labels.get(upd.targetId) ?? "", formatDuration(upd.targetSeconds), formatKm(upd.targetMeters)), "");
    }
    if (upd.status === "running") prevTarget.current = upd.targetId;
    if (upd.reroutes > prevReroutes.current && alertAllowed()) {
      void tripAlert(t.mobile.notifyRerouted, t.mobile.notifyReroutedText);
    }
    prevReroutes.current = upd.reroutes;
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [upd?.targetId, upd?.status, upd?.reroutes, tripActive]);

  // Afastou-se ~1 km da parada: quando o app está minimizado, envia notificação interativa com botões de confirmação.
  const prevLeavePrompt = useRef(false);
  useEffect(() => {
    const asking = Boolean(tripActive && upd?.leavePrompt);
    if (asking && !prevLeavePrompt.current && document.visibilityState !== "visible") {
      const stopName = trip?.arrivedId ? (labels.get(trip.arrivedId) ?? "") : "";
      void tripLeaveAlert(t.trip.leaveTitle, t.trip.leaveBody(stopName), t.trip.leaveYes, t.trip.leaveNo);
    }
    prevLeavePrompt.current = asking;
  }, [tripActive, upd?.leavePrompt, trip?.arrivedId, labels, t.trip]);

  // Recebe a resposta ("Sim, seguindo" / "Ainda não") tocada direto na notificação do Android.
  const { answerLeave } = tripHook;
  useEffect(() => {
    if (!isTauri() || !tripActive) return;
    let unlisten: (() => void) | undefined;
    const checkPendingDecision = () => {
      void takeAndroidLeaveDecision().then((yes) => {
        if (typeof yes === "boolean") void answerLeave(yes);
      });
    };
    void import("@tauri-apps/api/event").then(async ({ listen }) => {
      unlisten = await listen<boolean>("trip-service://leave-decision", (ev) => {
        if (typeof ev.payload === "boolean") void answerLeave(ev.payload);
      });
    });
    checkPendingDecision();
    const poll = setInterval(checkPendingDecision, 2000);
    document.addEventListener("visibilitychange", checkPendingDecision);
    return () => {
      unlisten?.();
      clearInterval(poll);
      document.removeEventListener("visibilitychange", checkPendingDecision);
    };
  }, [tripActive, answerLeave]);

  // Atualização pelo GitHub: ao abrir (se a pessoa não desligou), depois do tutorial e do "continuar".
  const autoChecked = useRef(false);
  useEffect(() => {
    if (autoChecked.current || !settings.updates.auto || tourOpen || resumeAsk || !isTauri()) return;
    autoChecked.current = true;
    void checkUpdate()
      .then((info) => info && setUpdateInfo(info))
      .catch(() => null);
  }, [settings.updates.auto, tourOpen, resumeAsk]);
  /** "Verificar agora", nas Configurações. */
  const checkUpdateNow = useCallback(async (): Promise<"found" | "none" | "error"> => {
    try {
      const info = await checkUpdate();
      if (!info) return "none";
      setUpdateInfo(info);
      return "found";
    } catch {
      return "error";
    }
  }, []);

  // Pergunta do primeiro uso (só no Android): padrão desligado. Espera o tutorial e o "continuar".
  const [notifyAsk, setNotifyAsk] = useState(false);
  useEffect(() => {
    if (notificationsAvailable() && !settings.notifications.asked && !tourOpen && !resumeAsk) setNotifyAsk(true);
  }, [settings.notifications.asked, tourOpen, resumeAsk]);
  const answerNotifyAsk = async (yes: boolean) => {
    setNotifyAsk(false);
    const granted = yes ? await requestNotificationPermission() : false;
    setSettings((s) => ({ ...s, notifications: { ...s.notifications, asked: true, enabled: granted } }));
  };

  /** Estatísticas anônimas desta viagem (só se a pessoa aceitar enviar): números e o aparelho. */
  const buildTripReport = useCallback(async (): Promise<Record<string, unknown> | null> => {
    if (!trip) return null;
    const r = routeRef.current;
    const theme = document.documentElement.getAttribute("data-theme") === "dark" ? "dark" : "light";
    try {
      return await tripReport({
        extra: {
          stopsPlanned: trip.stopsPlanned,
          roundTrip: r.endSame,
          hasEnd: !r.endSame && r.end !== null,
          restBreaks: r.breaks.length,
          restBreakMinutes: r.breaks.reduce((sum, b) => sum + b.minutes, 0),
          headingUp,
        },
        planned: trip.initial.map((leg, i) => ({ ...leg, dwellSeconds: leg.dwellSeconds, restBreak: r.breaks.some((b) => b.after === i) })),
        device: await collectDevice(theme, settings.fontSize),
        locale,
        appVersion: engineVersion || "0.0.0",
      });
    } catch {
      return null;
    }
  }, [engineVersion, headingUp, locale, settings.fontSize, trip]);

  const beginTrip = async () => {
    setTripStarting(true);
    const result = await tripHook.start();
    setTripStarting(false);
    if (result === "gps" || result === "failed") say(t.gps.failed);
    else if (result === "nothing") say(t.trip.nothingLeft);
  };
  /** Viagem de teste (só em desenvolvimento): um carro de mentira percorre a rota. */
  const beginTestTrip = async () => {
    setTripStarting(true);
    const result = await tripHook.start(SIM_SPEED_KMH);
    setTripStarting(false);
    if (result === "nothing") say(t.trip.nothingLeft);
    else if (result !== "ok") say(t.gps.failed);
  };
  // ---------- Salvar, abrir, relatório e fechar (rotas salvas) ----------
  const refreshRecent = useCallback(() => {
    if (!isTauri() || phoneUi) return;
    void libraryRecent(10)
      .then(setRecent)
      .catch(() => setRecent([]));
  }, [phoneUi]);
  useEffect(() => {
    refreshRecent();
    if (isTauri() && !phoneUi) {
      void libraryInfo().then(setLibInfo).catch(() => null);
      void libraryGetWindow()
        .then((w) => {
          managerWinRef.current = w;
          setManagerWin(w);
        })
        .catch(() => null);
    }
  }, [refreshRecent, phoneUi]);

  /** Há o que salvar: rota nova ainda não salva, ou uma salva que foi alterada. */
  const isDirty =
    !phoneUi &&
    isTauri() &&
    hasContent(route) &&
    !onlyDefaultPlaces(route, settings.defaultStart, settings.defaultEnd) &&
    (savedId === null || routeSignature(route) !== savedSig);
  const dirtyRef = useRef(false);
  dirtyRef.current = isDirty;
  const guardUnsaved = (next: () => void) => {
    if (isDirty) setUnsaved({ next });
    else next();
  };

  /** Guarda a rota inteira no banco local (retrato completo e captura do mapa). */
  const persistRoute = async (mode: "same" | "new", nickname: string): Promise<boolean> => {
    setSaving(true);
    try {
      let planToSave = plan;
      if (!planToSave?.streetLegs?.some((leg) => leg.coordinates.length >= 2)) {
        const req = buildRequest(route);
        if (req) {
          const lockedReq = { ...req, locks: Object.fromEntries(route.stops.map((s, i) => [s.id, i])) };
          const fetched = await planRoute(lockedReq).catch(() => null);
          if (fetched) {
            planToSave = { ...fetched, lockedCount: Object.keys(route.locks).length };
            setPlan(planToSave);
          }
        }
      }
      const nick = nickname.trim();
      const favorite = mode === "same" ? savedFavorite : false;
      const saved = await librarySave({
        id: mode === "same" ? savedId : null,
        meta: metaOf(route, planToSave, ai, nick, favorite),
        data: snapshotOf(route, planToSave, ai, engineVersion),
        mapJpegBase64: (await captureMap.current?.()) ?? null,
      });
      setSavedId(saved.id);
      setSavedSig(routeSignature(route));
      setSavedName(nick);
      setSavedFavorite(favorite);
      say(t.library.saved);
      refreshRecent();
      return true;
    } catch {
      say(t.library.saveFail);
      return false;
    } finally {
      setSaving(false);
    }
  };
  const requestSave = () => {
    if (!hasContent(route)) {
      say(t.library.saveEmpty);
      return;
    }
    if (!settings.libraryConsent) setConsentAsk(true);
    else setSaveOpen(true);
  };

  /** Abre uma rota salva no planejador; se ela foi guardada sem traçado pelas ruas, busca-o mantendo a ordem salva. */
  const loadSaved = async (id: string, follow: boolean) => {
    try {
      const record = await libraryGet(id);
      const snapshot = record?.data as RouteSnapshot | undefined;
      if (!record || !snapshot?.route) {
        say(t.library.loadFail);
        return;
      }
      const next = { ...EMPTY_ROUTE, ...snapshot.route };
      const hasStreets = Boolean(snapshot.plan?.streetLegs?.some((leg) => leg.coordinates.length >= 2));
      if (hasStreets) {
        repairSavedRef.current = null;
        skipPlanKey.current = requestKey(next);
      } else {
        repairSavedRef.current = { id: record.id, keepAi: Boolean(snapshot.ai) };
        skipPlanKey.current = null;
        setReplanNonce((n) => n + 1);
      }
      loadedPlan.current = snapshot.plan;
      setRoute(next);
      setPlan(snapshot.plan);
      setFailed(null);
      setCalculating(!hasStreets);
      setAi(snapshot.ai ? { status: "done", ...snapshot.ai } : null);
      setInfo(null);
      setSavedId(record.id);
      setSavedSig(routeSignature(next));
      setSavedName(record.nickname);
      setSavedFavorite(record.favorite);
      setManagerOpen(false);
      // Só aqui os serviços são chamados: a pessoa quer seguir a rota.
      if (follow) setTimeout(() => startTripFlow(), 80);
    } catch {
      say(t.library.loadFail);
    }
  };
  const openSaved = (id: string, follow: boolean) => guardUnsaved(() => void loadSaved(id, follow));

  /** Relatório de uma rota salva: montado só com o que está no banco (nenhum cálculo nem consulta). */
  const reportFromSaved = async (id: string) => {
    try {
      const record = await libraryGet(id);
      const snapshot = record?.data as RouteSnapshot | undefined;
      if (!record || !snapshot?.plan || !snapshot.route) {
        say(t.library.reportFail);
        return;
      }
      const now = Date.now();
      const doc = departureReport(
        { locale, version: engineVersion, now, mapJpegBase64: await libraryMap(id).catch(() => null) },
        { ...EMPTY_ROUTE, ...snapshot.route },
        snapshot.plan,
        snapshot.ai?.review?.explanation ?? null,
      );
      if (!doc) {
        say(t.library.reportFail);
        return;
      }
      const saved = await saveReport(doc, reportFileName("departure", locale, now));
      say(saved.path);
    } catch {
      say(t.library.reportFail);
    }
  };

  // Fechar a janela (só no computador): salva no banco local a posição/tamanho do gestor de rotas
  // (se mudou) e pergunta antes caso haja alterações não salvas na rota.
  const closingRef = useRef(false);
  useEffect(() => {
    if (!isTauri() || /Android/i.test(navigator.userAgent)) return;
    let unlisten: (() => void) | undefined;
    void import("@tauri-apps/api/window").then(async ({ getCurrentWindow }) => {
      const win = getCurrentWindow();
      const finishClose = async () => {
        if (closingRef.current) return;
        closingRef.current = true;
        if (managerWinDirtyRef.current) {
          await librarySaveWindow(managerWinRef.current).catch(() => null);
          managerWinDirtyRef.current = false;
        }
        await win.destroy();
      };
      unlisten = await win.onCloseRequested((event) => {
        if (closingRef.current) return;
        event.preventDefault();
        if (dirtyRef.current) {
          setUnsaved({ next: () => void finishClose() });
          return;
        }
        void finishClose();
      });
    });
    return () => unlisten?.();
  }, []);
  const requestClose = () => {
    void import("@tauri-apps/api/window").then(({ getCurrentWindow }) => getCurrentWindow().close());
  };

  const startTripFlow = () => {
    if (localStorage.getItem(TRIP_WARNING_KEY) === null) setTripWarning(true);
    else void beginTrip();
  };
  useEffect(() => {
    const r = routeRef.current;
    if (plan !== null && plan === loadedPlan.current) return; // comentário da IA já veio do banco
    if (!aiEnabled || !plan || !r.start) {
      setAi(null);
      return;
    }
    const byId = new Map(r.stops.map((s) => [s.id, s]));
    const ordered = plan.order.map((id) => byId.get(id));
    if (ordered.some((s) => !s)) return;
    const stops = ordered as Place[];
    const final = r.endSame ? r.start : r.end;
    const labels = [r.start.label, ...stops.map((s) => s.label), ...(final && (r.endSame || r.end) ? [final.label] : [])];
    if (labels.length - 1 !== plan.legSeconds.length) return;
    const signature = stops.map((s) => s.id).join("|");

    let cancelled = false;
    const timer = setTimeout(async () => {
      setAi((prev) => (prev && prev.signature === signature ? prev : { status: "loading", tier: "local", review: null, verdict: null, signature }));
      try {
        const out = await aiReview({
          labels,
          legMinutes: plan.legSeconds.map((s) => Math.round(s / 60)),
          roundTrip: r.endSame,
          lockedCount: plan.lockedCount,
          stopCount: stops.length,
          exact: plan.exact,
          language: t.aiLanguage,
        });
        if (cancelled) return;
        const review = out.review;
        let verdict: AiState["verdict"] = null;
        setAi({ status: "done", tier: out.tier, review, verdict, signature });

        if (review?.suggestion && review.suggestedStops) {
          const locks = await locksFromSuggestion(stops.map((s) => s.id), review.suggestedStops);
          const request = locks && buildRequest({ ...r, stops, locks });
          if (!locks || !request) verdict = { kind: "unchecked" };
          else {
            try {
              const suggested = await planRoute(request);
              const judged = await judgeSuggestion(plan.totalSeconds, suggested.totalSeconds);
              verdict = judged.faster
                ? { kind: "faster", diffSeconds: judged.diffSeconds, order: suggested.order.map((id) => byId.get(id)?.label ?? ""), locks }
                : { kind: "slower", diffSeconds: judged.diffSeconds };
            } catch {
              verdict = { kind: "unchecked" };
            }
          }
          if (!cancelled) setAi({ status: "done", tier: out.tier, review, verdict, signature });
        }
      } catch {
        if (!cancelled) setAi({ status: "done", tier: "local", review: null, verdict: null, signature });
      }
    }, 800);
    return () => {
      cancelled = true;
      clearTimeout(timer);
    };
    // O comentário acompanha o resultado do cálculo; o resto vem de `routeRef`.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [plan, aiEnabled, t]);

  // ---------- Arrastar e pausas ----------

  /** Arrasta uma linha da lista (parada ou pausa); o motor aplica as regras das travas e das pausas. */
  const moveRow = useCallback(
    async (from: number, to: number) => {
      if (tripActive) {
        // Na viagem tudo está travado: a pessoa move uma parada pendente para onde quiser (pausas ficam).
        const rows = rowsOf(route.stops, route.breaks);
        const a = rows[from];
        const b = rows[to];
        if (!a || !b || a.kind !== "stop" || b.kind !== "stop" || route.done.includes(a.stop.id)) return;
        const stops = [...route.stops];
        const [moved] = stops.splice(a.index, 1);
        stops.splice(b.index, 0, moved);
        setRoute((r) => ({ ...r, stops, locks: Object.fromEntries(stops.map((s, i) => [s.id, i])) }));
        return;
      }
      try {
        const moved = await reorderRows({
          stopIds: route.stops.map((s) => s.id),
          locks: route.locks,
          breaks: route.breaks,
          from,
          to,
          hasFinal: hasFinalLeg(route),
        });
        setRoute((r) => ({
          ...r,
          stops: applyOrder(r.stops, moved.stopIds),
          locks: moved.locks,
          breaks: moved.breaks,
        }));
      } catch (e) {
        if (e instanceof ReorderRefused) say(e.reason === "adjacent" ? t.breaks.adjacent : t.breaks.edge);
      }
    },
    [route, say, t, tripActive],
  );

  /** Remove a parada; as pausas depois dela sobem um trecho. */
  const removeStopAndFixBreaks = useCallback(
    async (id: string) => {
      const index = route.stops.findIndex((s) => s.id === id);
      const next = removeStop(route, id);
      setRoute(next);
      try {
        const breaks = await normalizeBreaks(route.breaks, next.stops.length, hasFinalLeg(next), index >= 0 ? index : null);
        setRoute((r) => (r.stops.length === next.stops.length ? { ...r, breaks } : r));
      } catch {
        /* sem normalizar: o efeito abaixo ajusta quando der */
      }
    },
    [route],
  );

  // Pausas sempre dentro dos trechos que existem (ex.: ao desligar a ida e volta).
  const finalLeg = hasFinalLeg(route);
  useEffect(() => {
    if (route.breaks.length === 0) return;
    normalizeBreaks(route.breaks, route.stops.length, finalLeg, null)
      .then((breaks) => {
        if (JSON.stringify(breaks) !== JSON.stringify(route.breaks)) setRoute((r) => ({ ...r, breaks }));
      })
      .catch(() => {});
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [route.stops.length, finalLeg, route.breaks.length]);

  /** Trechos para a pausa nova: "Entre A e B", com o que já tem pausa desabilitado. */
  const legOptions = useMemo<LegOption[]>(() => {
    if (!route.start) return [];
    const names = [
      t.breaks.startName,
      ...route.stops.map((s) => s.label),
      ...(finalLeg ? [route.endSame ? t.breaks.backName : (route.end?.label ?? t.breaks.endName)] : []),
    ];
    const taken = new Set(route.breaks.map((b) => b.after));
    return names.slice(0, -1).map((from, i) => ({
      value: i,
      label: t.breaks.leg(from, names[i + 1]),
      disabled: taken.has(i),
    }));
  }, [route, finalLeg, t]);

  const copyLink = useCallback(async () => {
    const shared = toSharedRoute(route);
    if (!shared) return;
    try {
      const path = await sharedRoutePath(shared);
      await navigator.clipboard.writeText(`${SHARE_ORIGIN}${path}`);
      say(t.actions.linkCopied);
    } catch {
      say(t.common.copyFailed);
    }
  }, [route, say, t]);

  const copyText = useCallback(async () => {
    if (!plan) {
      say(t.actions.copyFailed);
      return;
    }
    try {
      const links = await googleMapsLinks(
        [route.start, ...route.stops, route.endSame ? route.start : route.end]
          .filter((p): p is Place => p !== null)
          .map(({ lat, lng }) => ({ lat, lng })),
      );
      const text = routeText(t, route, plan, links);
      if (!text) return;
      await navigator.clipboard.writeText(text);
      say(t.actions.copied);
    } catch {
      say(t.actions.copyFailed);
    }
  }, [plan, route, say, t]);

  /** Relatório em PDF (de saída ou final): captura o mapa, o motor diagrama e o arquivo abre no leitor. */
  const makeReport = useCallback(
    async (kind: "departure" | "final") => {
      if (reporting) return;
      setReporting(true);
      try {
        const context = { locale, version: engineVersion, now: Date.now(), mapJpegBase64: await captureMap.current?.() ?? null };
        let doc;
        if (kind === "departure") {
          doc = plan ? departureReport(context, route, plan, ai?.review?.explanation ?? null) : null;
        } else {
          const summary = trip?.summary;
          doc = summary ? finalReport(context, route, summary, route.stops.length) : null;
        }
        if (!doc) {
          say(t.actions.reportBlocked);
          return;
        }
        const name = reportFileName(kind, locale, context.now);
        const saved = await saveReport(doc, name);
        // Celular: abre a folha de compartilhar com o PDF (o arquivo fica numa pasta do app, difícil de achar).
        // Computador: o PDF já abriu no leitor; o aviso mostra onde ficou.
        let shared = false;
        if (/Android/i.test(navigator.userAgent) && typeof navigator.canShare === "function") {
          const bytes = Uint8Array.from(atob(saved.pdfBase64), (c) => c.charCodeAt(0));
          const file = new File([bytes], `${name}.pdf`, { type: "application/pdf" });
          if (navigator.canShare({ files: [file] })) {
            await navigator.share({ files: [file], title: name }).catch(() => null);
            shared = true;
          }
        }
        if (!shared) say(saved.path);
      } catch {
        say(t.actions.reportBlocked);
      } finally {
        setReporting(false);
      }
    },
    [ai, engineVersion, locale, plan, reporting, route, say, t, trip],
  );

  /** Compartilhar: a folha do sistema (Android) com o texto e o link; onde não há, copia o link. */
  const shareRoute = useCallback(async () => {
    const shared = toSharedRoute(route);
    if (!shared) return;
    try {
      const link = `${SHARE_ORIGIN}${await sharedRoutePath(shared)}`;
      if (typeof navigator.share === "function") {
        let text = "";
        if (plan) {
          const links = await googleMapsLinks(
            [route.start, ...route.stops, route.endSame ? route.start : route.end]
              .filter((p): p is Place => p !== null)
              .map(({ lat, lng }) => ({ lat, lng })),
          ).catch(() => []);
          text = routeText(t, route, plan, links) ?? "";
        }
        await navigator.share({ title: t.actions.shareTitle, text, url: link });
      } else {
        await navigator.clipboard.writeText(link);
        say(t.actions.linkCopied);
      }
    } catch (e) {
      // Fechar a folha sem compartilhar não é erro.
      if (!(e instanceof DOMException && e.name === "AbortError")) say(t.actions.copyFailed);
    }
  }, [plan, route, say, t]);

  // Links abertos no app: ao abrir (partida a frio, linha de comando, intent VIEW ou Compartilhar SEND) e com o app já aberto.
  useEffect(() => {
    if (!isTauri()) {
      if (isSharedRouteUrl(window.location.href)) void openSharedUrl(window.location.href);
      return;
    }
    let unlisten: (() => void) | undefined;
    const pullAndroidUrl = () => {
      void takeAndroidSharedUrl().then((u) => {
        if (u) void openSharedUrl(u);
      });
    };
    void import("@tauri-apps/plugin-deep-link").then(async (deep) => {
      const [first, pending, androidUrl] = await Promise.all([
        deep.getCurrent().catch(() => null),
        takePendingUrls().catch(() => [] as string[]),
        takeAndroidSharedUrl(),
      ]);
      const initial = [...(first ?? []), ...pending, ...(androidUrl ? [androidUrl] : [])];
      initial.forEach((url) => void openSharedUrl(url));
      unlisten = await deep.onOpenUrl((urls) => urls.forEach((url) => void openSharedUrl(url)));
    });
    document.addEventListener("visibilitychange", pullAndroidUrl);
    window.addEventListener("focus", pullAndroidUrl);
    return () => {
      unlisten?.();
      document.removeEventListener("visibilitychange", pullAndroidUrl);
      window.removeEventListener("focus", pullAndroidUrl);
    };
  }, [openSharedUrl]);

  // Limpa o estado visual de arrastar link caso a janela perca foco ou o arrasto termine fora.
  useEffect(() => {
    const clearDrag = () => {
      internalDragRef.current = false;
      setLinkDropActive(false);
    };
    window.addEventListener("blur", clearDrag);
    window.addEventListener("dragend", clearDrag);
    return () => {
      window.removeEventListener("blur", clearDrag);
      window.removeEventListener("dragend", clearDrag);
    };
  }, []);

  // ---------- Mapa ----------

  const { start, end, endSame, stops } = route;
  const mapPoints = useMemo<MapPoint[]>(() => {
    const points: MapPoint[] = [];
    const done = new Set(route.done);
    if (start) points.push({ id: start.id, lat: start.lat, lng: start.lng, kind: endSame ? "round" : "start" });
    stops.forEach((s, i) => points.push({ id: s.id, lat: s.lat, lng: s.lng, kind: "stop", n: i + 1, done: done.has(s.id) }));
    if (!endSame && end) points.push({ id: end.id, lat: end.lat, lng: end.lng, kind: "end" });
    return points;
  }, [start, end, endSame, stops, route.done]);

  const path = useMemo<[number, number][]>(() => {
    if (!start) return [];
    const line: [number, number][] = [[start.lng, start.lat], ...stops.map((s): [number, number] => [s.lng, s.lat])];
    const finalPlace = endSame ? start : end;
    if (finalPlace && (stops.length > 0 || !endSame)) line.push([finalPlace.lng, finalPlace.lat]);
    return line.length >= 2 ? line : [];
  }, [start, end, endSame, stops]);

  const doneLegs = useMemo(() => {
    const done = new Set(route.done);
    return new Set(stops.flatMap((s, i) => (done.has(s.id) ? [i] : [])));
  }, [stops, route.done]);

  // Reenquadra quando o conjunto de pontos muda, não quando só a ordem muda.
  const fitKey = useMemo(() => {
    if (mapPoints.length === 0) return null;
    return mapPoints
      .map((p) => `${p.lat.toFixed(5)},${p.lng.toFixed(5)}`)
      .sort()
      .join("|");
  }, [mapPoints]);

  // Reserva no mapa o espaço dos blocos: as colunas ocupam o lado, o bloco solto da base reserva um pouco embaixo.
  const compact = useCompact();

  // Arraste externo de qualquer texto ou link no PC: exibe o desfoque em tela cheia e aceita só URLs de rotas.arqueirover.de.
  const dropActionRef = useRef<(url: string | null, hadContent: boolean) => void>(() => {});
  dropActionRef.current = (validUrl, hadContent) => {
    if (validUrl) {
      guardUnsaved(() => void openSharedUrl(validUrl));
    } else if (hadContent) {
      say(t.mobile.dropLinkRejected);
    }
  };
  useEffect(() => {
    if (compact) {
      setLinkDropActive(false);
      return;
    }
    const hasDraggedText = (dt: DataTransfer | null): boolean => {
      if (!dt) return false;
      const types = Array.from(dt.types ?? []);
      if (types.includes("Files") && !types.includes("text/uri-list") && !types.includes("text/plain")) {
        return false;
      }
      if (Array.from(dt.items ?? []).some((item) => item.kind === "string")) return true;
      return types.some((tp) => tp !== "Files");
    };
    const onDragStart = () => {
      internalDragRef.current = true;
    };
    const onDragEnd = () => {
      internalDragRef.current = false;
      setLinkDropActive(false);
    };
    const onDragEnter = (e: DragEvent) => {
      if (internalDragRef.current || !hasDraggedText(e.dataTransfer)) return;
      e.preventDefault();
      setLinkDropActive(true);
    };
    const onDragOver = (e: DragEvent) => {
      if (internalDragRef.current || !hasDraggedText(e.dataTransfer)) return;
      e.preventDefault();
      if (e.dataTransfer) e.dataTransfer.dropEffect = "copy";
      setLinkDropActive(true);
    };
    const onDragLeave = (e: DragEvent) => {
      if (internalDragRef.current) return;
      const rel = e.relatedTarget;
      if (rel === null || !(rel instanceof Node) || !document.documentElement.contains(rel)) {
        setLinkDropActive(false);
      }
    };
    const onDrop = (e: DragEvent) => {
      const wasInternal = internalDragRef.current;
      internalDragRef.current = false;
      setLinkDropActive(false);
      if (wasInternal || !hasDraggedText(e.dataTransfer)) return;
      e.preventDefault();
      e.stopPropagation();
      const { validUrl, hadContent } = extractRotasDomainUrlFromDrop(e.dataTransfer);
      dropActionRef.current(validUrl, hadContent);
    };
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") setLinkDropActive(false);
    };
    window.addEventListener("dragstart", onDragStart, true);
    window.addEventListener("dragend", onDragEnd, true);
    window.addEventListener("dragenter", onDragEnter, true);
    window.addEventListener("dragover", onDragOver, true);
    window.addEventListener("dragleave", onDragLeave, true);
    window.addEventListener("drop", onDrop, true);
    window.addEventListener("keydown", onKeyDown, true);
    return () => {
      window.removeEventListener("dragstart", onDragStart, true);
      window.removeEventListener("dragend", onDragEnd, true);
      window.removeEventListener("dragenter", onDragEnter, true);
      window.removeEventListener("dragover", onDragOver, true);
      window.removeEventListener("dragleave", onDragLeave, true);
      window.removeEventListener("drop", onDrop, true);
      window.removeEventListener("keydown", onKeyDown, true);
    };
  }, [compact]);
  const mapPadding = useMemo(() => {
    // Celular: os blocos ficam numa gaveta embaixo; o mapa reserva a base e as laterais ficam livres.
    if (compact) return { top: tripActive ? 210 : 60, right: 24, bottom: tripActive ? 72 : Math.round(window.innerHeight * 0.6), left: 24 };
    const { left, right, free } = settings.layout;
    const bottomFree = Object.values(free).some((p) => p.v === "bottom");
    return { top: 60, right: right.length ? 440 : 60, bottom: bottomFree ? 220 : 60, left: left.length ? 440 : 60 };
  }, [compact, settings.layout, tripActive]);

  /** Todos os locais da rota: início, paradas e fim. */
  const routePlaces = useMemo(
    () => [route.start, ...route.stops, route.endSame ? null : route.end].filter((p): p is Place => p !== null),
    [route.start, route.stops, route.endSame, route.end],
  );
  const infoPlace = info?.placeId ? routePlaces.find((p) => p.id === info.placeId) : undefined;
  const infoIsStop = !!infoPlace && route.stops.some((s) => s.id === infoPlace.id);
  const placeFromInfo = (current: NonNullable<typeof info>): Place =>
    makePlace({ lat: current.lat, lng: current.lng }, current.address || formatLatLng(current.lat, current.lng));

  const popup =
    info && info.leg === undefined ? (
      <PlacePopup
        t={t}
        title={infoPlace ? infoPlace.label : (info.address ?? null)}
        role={
          !infoPlace
            ? undefined
            : infoPlace.id === route.start?.id
              ? t.popup.roleStart
              : infoIsStop
                ? t.popup.roleStop(route.stops.findIndex((s) => s.id === infoPlace.id) + 1)
                : t.popup.roleEnd
        }
        address={info.address}
        lat={info.lat}
        lng={info.lng}
        onCopy={() => {
          const text = `${info.lat.toFixed(6)}, ${info.lng.toFixed(6)}`;
          void navigator.clipboard?.writeText(text).then(
            () => say(t.popup.coordsCopied),
            () => say(t.common.copyFailed),
          );
        }}
        actions={
          infoPlace
            ? []
            : [
                {
                  badge: String(Math.min(route.stops.length + 1, MAX_STOPS)),
                  title: t.popup.addStop,
                  description: route.stops.length >= MAX_STOPS ? t.popup.limitReached(MAX_STOPS) : t.popup.addStopDesc,
                  primary: true,
                  disabled: route.stops.length >= MAX_STOPS,
                  onClick: () => {
                    addStopAt(placeFromInfo(info), true);
                    setInfo(null);
                  },
                },
                {
                  badge: "A",
                  title: t.popup.setStart,
                  description: route.start ? t.popup.replaces(route.start.label) : t.popup.startDesc,
                  onClick: () => {
                    const place = placeFromInfo(info);
                    setRoute((r) => ({ ...r, start: place }));
                    setInfo(null);
                  },
                },
                {
                  badge: "B",
                  title: t.popup.setEnd,
                  description: !route.endSame && route.end ? t.popup.replaces(route.end.label) : t.popup.endDesc,
                  onClick: () => {
                    const place = placeFromInfo(info);
                    setRoute((r) => ({ ...r, endSame: false, end: place }));
                    setInfo(null);
                  },
                },
              ]
        }
        footer={
          infoPlace && infoIsStop ? (
            <button
              type="button"
              className="self-start rounded-[var(--radius)] border border-line-strong px-2.5 py-1.5 text-xs font-medium text-red-700 hover:bg-red-500/10 dark:text-red-400"
              onClick={() => {
                void removeStopAndFixBreaks(infoPlace.id);
                setInfo(null);
              }}
            >
              {t.popup.removeStop}
            </button>
          ) : undefined
        }
      />
    ) : null;

  /** Distância e tempo de um trecho, pelas ruas. */
  const legDetails = (() => {
    if (info?.leg === undefined) return null;
    const street = plan?.streetLegs?.[info.leg];
    const sequence = [
      route.start,
      ...route.stops,
      route.endSame ? route.start : route.end,
    ];
    const from = sequence[info.leg];
    const to = sequence[info.leg + 1];
    if (!street || !from || !to) return null;
    const planned = plan ? plan.legSeconds[info.leg] : undefined;
    return (
      <div className="flex w-56 max-w-full flex-col gap-1 pr-4 text-sm">
        <p className="flex items-center gap-1.5 text-xs font-medium uppercase tracking-wide text-muted">
          <span aria-hidden="true" className="h-2 w-5 rounded-full" style={{ backgroundColor: legColor(info.leg) }} />
          {t.leg.title(info.leg + 1)}
        </p>
        <p className="font-semibold">
          {from.label} → {to.label}
        </p>
        <p className="tabular text-base font-semibold">
          {formatKm(street.meters)} · {formatDuration(street.seconds)}
        </p>
        <p className="text-xs text-muted">{t.leg.note(plan?.streetSource ?? "")}</p>
        {planned !== undefined && Math.abs(planned - street.seconds) >= 60 && (
          <p className="text-xs text-muted">{t.leg.traffic(formatDuration(planned))}</p>
        )}
      </div>
    );
  })();

  /** O carro no mapa; ao chegar numa parada, a bandeira fica presa nela até ~60 m (depois volta a seta). */
  const tripMe = useMemo(() => {
    if (!tripActive || !trip?.update) return null;
    const { update } = trip;
    if (update.status === "arrived" && trip.arrivedId) {
      const stop = routePlaces.find((p) => p.id === trip.arrivedId);
      if (stop && distanceMeters({ lat: update.position[1], lng: update.position[0] }, stop) <= 60) {
        return { lat: stop.lat, lng: stop.lng, heading: null, speedKmh: 0, arrived: true };
      }
    }
    return { lat: update.position[1], lng: update.position[0], heading: update.heading, speedKmh: update.speedKmh, arrived: false };
  }, [routePlaces, trip, tripActive]);
  /** Tudo o que falta da viagem, para a visão geral quando está parada. */
  const tripOverview = useMemo<[number, number][] | null>(() => {
    if (!tripLegs) return null;
    return tripLegs.flatMap((leg) => leg.coordinates);
  }, [tripLegs]);

  // Computador: só ícones (engrenagem das configurações, ajuda e nova rota).
  const toolbar: ToolbarAction[] = [
    { id: "config", label: t.map.settings, icon: <GearIcon />, onSelect: () => setSettingsOpen(true) },
    { id: "ajuda", label: t.map.about, icon: <HelpIcon />, onSelect: () => setAboutOpen(true) },
    ...(tripActive ? [] : [{ id: "nova", label: t.mobile.newRoute, icon: <PlusIcon />, onSelect: () => setNewRouteAsk(true) }]),
    ...(import.meta.env.DEV && !tripActive ? [{ id: "teste", label: t.trip.testTrip, icon: <PlayIcon />, onSelect: () => void beginTestTrip() }] : []),
  ];
  const tourSteps: TourStep[] = [
    ...(phoneUi ? [] : [{ target: "#bloco-rotas", text: t.library.tourRecent, prefer: ["right", "bottom"] as TourStep["prefer"] }]),
    { target: "#bloco-inicio", text: t.tour.start, prefer: ["left", "right", "bottom"] },
    { target: "#bloco-paradas", text: t.tour.stops, prefer: ["left", "right", "bottom"] },
    { target: "#bloco-resumo", text: t.tour.summary, prefer: ["right", "top"] },
    { target: "#bloco-acoes", text: t.tour.actions, prefer: ["left", "right", "bottom"] },
    { target: "#botao-menu", text: t.tour.settings, prefer: ["bottom", "left"] },
  ];

  const blocks: Record<BlockId, (frame: BlockFrame) => ReactNode> = {
    inicio: (frame) => (
      <StartEndBlock
        frame={frame}
        t={t}
        route={route}
        busy={busy === "stop" ? null : busy}
        locating={locating}
        onLocate={locateMe}
        suggestionsEnabled={suggestions}
        near={start}
        onSubmit={(target, text) => void submitText(target, text)}
        onPick={(target, s) => pickSuggestion(target, s)}
        onToggleSame={() => setRoute((r) => ({ ...r, endSame: !r.endSame }))}
        onTimeMode={(timeMode) => setRoute((r) => ({ ...r, timeMode, arriveAtStop: timeMode === "arrive" ? r.arriveAtStop : null }))}
        onArriveStop={(arriveAtStop) => setRoute((r) => ({ ...r, arriveAtStop }))}
        onDateTime={(dateTime) => setRoute((r) => ({ ...r, dateTime }))}
      />
    ),
    paradas: (frame) => (
      <StopsBlock
        frame={frame}
        t={t}
        route={route}
        plan={plan}
        busyAdd={busy === "stop"}
        suggestionsEnabled={suggestions}
        near={start}
        onAdd={(text) => void submitText("stop", text)}
        onPick={(s) => pickSuggestion("stop", s)}
        onRemove={(id) => void removeStopAndFixBreaks(id)}
        onMoveRow={(from, to) => void moveRow(from, to)}
        onBreakMinutes={(id, minutes) =>
          setRoute((r) => ({ ...r, breaks: r.breaks.map((b) => (b.id === id ? { ...b, minutes } : b)) }))
        }
        onRemoveBreak={(id) => setRoute((r) => ({ ...r, breaks: r.breaks.filter((b) => b.id !== id) }))}
        onAddBreak={() => setBreakDialog(true)}
        onRename={(id, label) =>
          setRoute((r) => ({ ...r, stops: r.stops.map((s) => (s.id === id ? { ...s, label, nickname: label } : s)) }))
        }
        tripActive={tripActive}
        onToggleLock={(id) => setRoute((r) => toggleLock(r, id))}
        onToggleDone={(id) =>
          setRoute((r) => ({ ...r, done: r.done.includes(id) ? r.done.filter((d) => d !== id) : [...r.done, id] }))
        }
        onDwell={(id, minutes) =>
          setRoute((r) => ({ ...r, stops: r.stops.map((s) => (s.id === id ? { ...s, dwellMinutes: minutes } : s)) }))
        }
        onArriveAt={(id, time) =>
          setRoute((r) => {
            if (time === null) return { ...r, arriveAtStop: null, timeMode: "depart", dateTime: "" };
            // Mesmo dia já escolhido (ou hoje); a hora vale para a chegada nesta parada.
            const day = r.dateTime.slice(0, 10) || toLocalInputValue(new Date()).slice(0, 10);
            return { ...r, arriveAtStop: id, timeMode: "arrive", dateTime: `${day}T${time}` };
          })
        }
      />
    ),
    rotas: (frame) => (
      <RecentRoutes
        frame={frame}
        t={t}
        recent={recent}
        currentId={savedId}
        onOpen={(id) => openSaved(id, false)}
        onOpenManager={() => setManagerOpen(true)}
      />
    ),
    acoes: (frame) => (
      <ActionsBlock frame={frame} t={t} route={route} onCopyLink={() => void copyLink()} onCopyText={() => void copyText()} onReport={() => void makeReport("departure")} onShare={() => void shareRoute()} reporting={reporting} />
    ),
    resumo: (frame) => (
      <SummaryBlock
        frame={frame}
        t={t}
        route={route}
        plan={plan}
        calculating={calculating}
        failed={failed}
        ai={ai}
        onAcceptAi={(locks, order) => {
          setRoute((r) => ({ ...r, locks }));
          say(t.ai.accepted(order.join(", ")));
        }}
        onStartTrip={startTripFlow}
        tripActive={tripActive}
        tripStarting={tripStarting}
        onSave={requestSave}
        saved={savedId !== null && !isDirty}
        windowMinutes={settings.arrivalWindowMinutes}
        onAvoidTolls={(on) => setRoute((r) => ({ ...r, avoidTolls: on }))}
      />
    ),
  };

  return (
    <div className="flex h-full flex-col">
      {hasCustomTitleBar(platform) && <TitleBar title={t.app.title} actions={toolbar} onClose={requestClose} />}
      {linkDropActive && !compact && (
        <div className="pointer-events-auto fixed inset-0 z-[100] flex items-center justify-center bg-page/55 p-5 backdrop-blur-md transition-opacity duration-150">
          <div className="pointer-events-none flex size-full flex-col items-center justify-center gap-3 rounded-2xl border-2 border-dashed border-accent bg-surface/45 text-center shadow-panel">
            <span className="grid size-14 place-items-center rounded-2xl bg-accent/15 text-accent">
              <LinkIcon />
            </span>
            <p className="text-lg font-semibold text-ink">{t.mobile.dropLinkHere}</p>
            <p className="text-xs text-muted">{t.mobile.dropLinkHint}</p>
          </div>
        </div>
      )}
      <main className="relative flex-1 overflow-hidden bg-page">
        {!hasCustomTitleBar(platform) && !compact && (
          <div className="glass absolute left-1/2 top-3 z-20 flex -translate-x-1/2 overflow-hidden rounded-[var(--radius)] border border-line shadow-panel">
            {toolbar.map((action) => (
              <button
                key={action.id}
                id={action.id === "config" ? "botao-menu" : undefined}
                type="button"
                title={action.label}
                aria-label={action.label}
                onClick={action.onSelect}
                className="grid size-10 place-items-center text-ink-2 hover:bg-hover hover:text-accent"
              >
                {action.icon}
              </button>
            ))}
          </div>
        )}
        <MapView
          points={mapPoints}
          path={path}
          legs={tripLegs ?? plan?.streetLegs ?? null}
          legColors={mapLegColors}
          legDurations={mapLegDurations}
          doneLegs={doneLegs}
          selectedLeg={info?.leg ?? null}
          fitKey={fitKey}
          captureRef={captureMap}
          padding={mapPadding}
          onContextAdd={(lat, lng) => void addAtPoint(lat, lng)}
          onMapClick={(lat, lng) => openInfo(lat, lng)}
          onPointClick={(id) => {
            const place = routePlaces.find((p) => p.id === id);
            if (place) openInfo(place.lat, place.lng, place.id);
          }}
          onLegClick={(leg, lat, lng) => setInfo({ lat, lng, leg })}
          me={tripMe}
          follow={tripActive && (trip.update?.status === "running" || trip.update?.status === "arrived")}
          tracking={tripActive && trip.update?.status !== "arrived"}
          overview={tripOverview}
          headingUp={headingUp}
          onToggleHeadingUp={() => setHeadingUp((on) => !on)}
          compassLabel={headingUp ? t.map.rotateOn : t.map.rotateOff}
          recenterLabel={t.map.recenter}
          compassHidden={compact}
          offCenter={mapOffCenter}
          onOffCenterChange={setMapOffCenter}
          recenterNonce={recenterNonce}
          driving={!stoppedLong}
          zoomKey={trip?.update?.targetId ?? null}
          popupAt={info ? { lat: info.lat, lng: info.lng } : null}
          onPopupClose={() => setInfo(null)}
          onError={(m) => say(`Mapa: ${m}`)}
        >
          {legDetails}
          {info && info.leg === undefined && popup}
        </MapView>

        {compact && (
          <MapButtons
            trip={tripActive}
            headingUp={headingUp}
            onToggleHeadingUp={() => setHeadingUp((on) => !on)}
            offCenter={mapOffCenter}
            onRecenter={() => {
              setMapOffCenter(false);
              setRecenterNonce((n) => n + 1);
            }}
            onShare={() => void shareRoute()}
            onNewRoute={() => setNewRouteAsk(true)}
            onSettings={() => setSettingsOpen(true)}
            onHelp={() => setAboutOpen(true)}
            canShare={route.start !== null && (route.stops.length > 0 || route.end !== null)}
            labels={{
              rotate: headingUp ? t.map.rotateOn : t.map.rotateOff,
              recenter: t.map.recenter,
              share: t.actions.share,
              newRoute: t.mobile.newRoute,
              settings: t.map.settings,
              help: t.mobile.help,
            }}
          />
        )}

        <Hud
          layout={settings.layout}
          onLayoutChange={(layout) => setSettings((s) => ({ ...s, layout }))}
          dragTitle={t.blocks.dragTitle}
          sheetLabel={t.app.panel}
          sheetCollapsed={tripActive}
          sheetCloseLabel={t.app.panelClose}
          sheetAutoCollapse={tripActive && moving}
          sheetFirstOpen={route.start ? "resumo" : "inicio"}
          tripActive={tripActive}
          onSheetOpenChange={setSheetOpen}
          blocks={blocks}
        />

        {settingsOpen && (
          <SettingsDialog
            t={t}
            settings={settings}
            onChange={setSettings}
            onClose={() => setSettingsOpen(false)}
            version={engineVersion}
            onCheckUpdate={checkUpdateNow}
            onRestartTutorial={() => {
              setSettingsOpen(false);
              setTourOpen(true);
            }}
          />
        )}
        {aboutOpen && (
          <AboutDialog
            t={t}
            locale={locale}
            settings={settings}
            theme={document.documentElement.getAttribute("data-theme") === "dark" ? "dark" : "light"}
            onNotify={say}
            onClose={() => setAboutOpen(false)}
          />
        )}
        {tourOpen && (
          <Tour
            t={t}
            steps={tourSteps}
            onClose={() => {
              localStorage.setItem(TOUR_KEY, "1");
              setTourOpen(false);
            }}
          />
        )}
        {breakDialog && (
          <BreakDialog
            t={t}
            options={legOptions}
            onCancel={() => setBreakDialog(false)}
            onConfirm={(minutes, after) => {
              setBreakDialog(false);
              setRoute((r) => ({
                ...r,
                breaks: [...r.breaks, { id: newId(), minutes, after }].sort((a, b) => a.after - b.after),
              }));
              say(t.breaks.added);
            }}
          />
        )}

        {tripActive && (
          <TripBar
            t={t}
            trip={trip}
            labels={new Map(routePlaces.map((p) => [p.id, p.label]))}
            achieved={achieved}
            minimized={compact && sheetOpen}
            onPause={() => void tripHook.pause()}
            onResume={() => void tripHook.resume()}
            onEnd={() => void tripHook.end()}
            onSpeed={tripHook.setSpeed}
          />
        )}
        {tripActive && trip.update?.leavePrompt && (
          <LeaveStopDialog
            t={t}
            stopName={trip.arrivedId ? (routePlaces.find((p) => p.id === trip.arrivedId)?.label ?? "") : ""}
            onYes={() => void tripHook.answerLeave(true)}
            onNo={() => void tripHook.answerLeave(false)}
          />
        )}
        {trip?.summary && (
          <TripStatsDialog
            t={t}
            summary={trip.summary}
            onClose={() => {
              forgetStoredRoute();
              tripHook.dismiss();
            }}
            onReport={() => void makeReport("final")}
            reporting={reporting}
            buildReport={buildTripReport}
            onSent={say}
          />
        )}
        {updateInfo && !tripActive && <UpdateDialog t={t} info={updateInfo} onClose={() => setUpdateInfo(null)} />}
        {managerOpen && (
          <RouteManager
            t={t}
            locale={locale}
            info={libInfo}
            windowState={managerWin}
            onWindowStateChange={updateManagerWin}
            onClose={() => setManagerOpen(false)}
            onOpenRoute={openSaved}
            onReport={(id) => void reportFromSaved(id)}
            onChanged={refreshRecent}
            say={say}
          />
        )}
        {consentAsk && (
          <PrivacyConsentDialog
            t={t}
            path={libInfo?.dir ?? libInfo?.defaultDir ?? ""}
            onAccept={() => {
              setSettings((cur) => ({ ...cur, libraryConsent: true }));
              setConsentAsk(false);
              setSaveOpen(true);
            }}
            onDecline={() => {
              setConsentAsk(false);
              afterSave.current = null;
            }}
          />
        )}
        {saveOpen && (
          <SaveRouteDialog
            t={t}
            existing={savedId !== null ? { id: savedId, nickname: savedName } : null}
            defaultNickname={defaultRouteNickname(new Date(), locale)}
            busy={saving}
            onSave={(mode, nickname) =>
              void persistRoute(mode, nickname).then((ok) => {
                if (!ok) return;
                setSaveOpen(false);
                const next = afterSave.current;
                afterSave.current = null;
                next?.();
              })
            }
            onCancel={() => {
              setSaveOpen(false);
              afterSave.current = null;
            }}
          />
        )}
        {unsaved && (
          <UnsavedDialog
            t={t}
            existingName={savedId !== null ? savedName || route.start?.label || "" : null}
            onSaveSame={() => {
              const next = unsaved.next;
              void persistRoute("same", savedName).then((ok) => {
                if (!ok) return;
                setUnsaved(null);
                next();
              });
            }}
            onSaveNew={() => {
              afterSave.current = unsaved.next;
              setUnsaved(null);
              requestSave();
            }}
            onDiscard={() => {
              const next = unsaved.next;
              setUnsaved(null);
              next();
            }}
            onCancel={() => setUnsaved(null)}
          />
        )}
        {newRouteAsk && (
          <NewRouteDialog
            t={t}
            confirmBeforeClear={phoneUi && (route.start !== null || route.stops.length > 0)}
            onClose={() => setNewRouteAsk(false)}
            onStartNew={() => {
              setNewRouteAsk(false);
              guardUnsaved(() => {
                setRoute(freshRoute());
                setPlan(null);
                setAi(null);
                setInfo(null);
                setSavedId(null);
                setSavedSig(null);
                forgetStoredRoute();
              });
            }}
            onOpenLink={(link) => {
              setNewRouteAsk(false);
              guardUnsaved(() => void openSharedUrl(link));
            }}
          />
        )}
        {notifyAsk && (
          <ConfirmDialog
            title={t.mobile.notifyAskTitle}
            body={t.mobile.notifyAskBody}
            yes={t.mobile.notifyAskYes}
            no={t.mobile.notifyAskNo}
            onYes={() => void answerNotifyAsk(true)}
            onNo={() => void answerNotifyAsk(false)}
          />
        )}
        {resumeAsk && !tourOpen && (
          <ResumeDialog
            t={t}
            summary={route.stops.length > 0 ? t.common.stops(route.stops.length) : (route.start?.label ?? "")}
            onContinue={() => setResumeAsk(false)}
            onFresh={() => {
              setRoute(freshRoute());
              setInfo(null);
              setSavedId(null);
              setSavedSig(null);
              setResumeAsk(false);
            }}
          />
        )}
        {tripWarning && (
          <TripWarningDialog
            t={t}
            onCancel={() => setTripWarning(false)}
            onAware={() => {
              localStorage.setItem(TRIP_WARNING_KEY, "1");
              setTripWarning(false);
              void beginTrip();
            }}
          />
        )}
        {toast && (
          <div
            role="status"
            className="glass absolute bottom-6 left-1/2 z-20 -translate-x-1/2 rounded-[var(--radius)] border border-line px-4 py-2 text-compact shadow-panel"
          >
            {toast.message}
            {toast.undo && (
              <button
                type="button"
                onClick={() => {
                  toast.undo?.();
                  setToast(null);
                }}
                className="ml-3 font-medium text-accent hover:underline"
              >
                {t.common.undo}
              </button>
            )}
          </div>
        )}
      </main>
    </div>
  );
}
