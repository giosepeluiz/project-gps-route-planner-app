import { useCallback, useEffect, useRef, useState } from "react";
import {
  deviceLocation,
  dismissLeaveAlert,
  planRoute,
  tripAnswerLeave,
  tripFinish,
  tripFix,
  tripPause,
  tripReplace,
  tripResume,
  tripSetRoute,
  tripStart,
  watchDevicePosition,
  type DevicePosition,
  type RouteLeg,
  type TripSummary,
  type TripUpdate,
} from "./engine";
import type { RouteState } from "./route";
import { buildTripSetup, legsOf, pendingIds, pendingTargets, remainingRequest } from "./trip";
import { SIM_INTERVAL_MS, SimCar } from "./trip-sim";

/** Android: o motor usa a leitura contínua do GPS. */
const isWatchPlatform = typeof navigator !== "undefined" && /Android/i.test(navigator.userAgent);

/** De quanto em quanto tempo se lê o GPS (ms), quando não há leitura contínua. */
const POLL_MS = 2500;
/** Com a leitura contínua (Android) o motor recebe cada leitura nova. */
const WATCH_POLL_MS = 1000;
/** Leitura contínua mais velha que isto (ms) não vale: pede uma avulsa. */
const WATCH_STALE_MS = 3_500;
/** Leituras seguidas sem resposta antes de pausar a viagem. */
const MAX_GPS_FAILURES = 5;

export interface TripState {
  update: TripUpdate | null;
  /** Atualizando a rota a partir da posição (desvio ou começo no meio do caminho). */
  rerouting: boolean;
  /** Parada em que chegou, enquanto espera sair ou retomar. */
  arrivedId: string | null;
  /** Estatísticas, quando a viagem acabou. */
  summary: TripSummary | null;
  /** Um trecho por destino (as paradas e depois o ponto final), para o mapa mostrar o que falta. */
  legs: RouteLeg[];
  /** Ids dos destinos, na ordem dos trechos. */
  targets: string[];
  /** Viagem de teste: um carro de mentira anda pela rota. */
  simulated: boolean;
  /** Velocidade do carro de teste (km/h). */
  speedKmh: number;
  /** O previsto por trecho no começo da viagem (base do relatório de estatísticas). */
  initial: { seconds: number; meters: number; dwellSeconds: number }[];
  /** Quantas paradas a viagem começou com. */
  stopsPlanned: number;
}

interface Handlers {
  /** Concluiu uma parada. */
  onArrive: (id: string, last: boolean) => void;
  /** O GPS parou: a viagem foi pausada. */
  onGpsLost: () => void;
}

export type StartResult = "ok" | "nothing" | "gps" | "failed";

/**
 * A viagem em andamento: lê o GPS, manda cada leitura ao motor e guarda o que
 * ele devolve. A decisão (chegou, saiu da rota, quanto falta) é toda do motor.
 */
export function useTrip(routeRef: { current: RouteState }, handlers: Handlers) {
  const [trip, setTrip] = useState<TripState | null>(null);
  const timer = useRef<ReturnType<typeof setInterval> | undefined>(undefined);
  const busy = useRef(false);
  const pendingTick = useRef(false);
  const failures = useRef(0);
  const active = useRef(false);
  const rerouting = useRef(false);
  const lastHeading = useRef<number | null>(null);
  /** Última posição lida do aparelho (a crua, não a colada na rota). */
  const lastPosition = useRef<DevicePosition | null>(null);
  const tripRef = useRef<TripState | null>(null);
  const syncing = useRef(false);
  const syncAgain = useRef(false);
  const retryTimer = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);
  /** Leitura contínua do GPS: a última posição e quando chegou. */
  const watched = useRef<{ position: DevicePosition; receivedAt: number } | null>(null);
  const stopWatch = useRef<(() => void) | null>(null);
  const watching = useRef(false);
  const lastFixAt = useRef(0);
  const car = useRef<SimCar | null>(null);
  const handlersRef = useRef(handlers);
  useEffect(() => {
    handlersRef.current = handlers;
  });

  tripRef.current = trip;

  const stopLoop = useCallback(() => {
    stopWatch.current?.();
    stopWatch.current = null;
    watching.current = false;
    watched.current = null;
    clearInterval(timer.current);
    timer.current = undefined;
    active.current = false;
  }, []);
  useEffect(() => stopLoop, [stopLoop]);

  /** Recalcula o que falta a partir de onde o carro está e troca os trechos da viagem. */
  const reroute = useCallback(async (here: DevicePosition) => {
    if (rerouting.current || syncing.current) return;
    rerouting.current = true;
    setTrip((t) => (t ? { ...t, rerouting: true } : t));
    try {
      const request = remainingRequest(routeRef.current, here, lastHeading.current);
      if (!request) return;
      const plan = await planRoute(request);
      const legs = legsOf(plan, here, routeRef.current);
      await tripSetRoute(legs);
      setTrip((t) => {
        if (!t) return t;
        const next = Math.max(0, t.targets.indexOf(t.update?.targetId ?? ""));
        const asRoute = legs.map((l) => ({ coordinates: l.line, seconds: l.seconds, meters: l.meters }));
        return { ...t, legs: [...t.legs.slice(0, next), ...asRoute] };
      });
    } catch {
      // sem rede ou sem rota: segue com a linha antiga até a próxima tentativa
    } finally {
      rerouting.current = false;
      setTrip((t) => (t ? { ...t, rerouting: false } : t));
    }
  }, [routeRef]);

  const finishNow = useCallback(
    async (summary: TripSummary | null) => {
      stopLoop();
      const result = summary ?? (await tripFinish(Date.now()).catch(() => null));
      if (summary) await tripFinish(Date.now()).catch(() => null);
      setTrip((t) => (t ? { ...t, summary: result, rerouting: false } : t));
    },
    [stopLoop],
  );

  /**
   * A lista de paradas mudou no meio da viagem (a pessoa concluiu, excluiu, incluiu ou moveu
   * uma): recalcula só o que falta, a partir de onde o carro está, e troca os trechos no
   * motor. Quem muda a lista é sempre a pessoa; o app nunca reordena sozinho.
   */
  const resync = useCallback(async (): Promise<void> => {
    const current = tripRef.current;
    const here = lastPosition.current;
    const u = current?.update;
    if (!current || !u || !here || current.summary) return;
    if (syncing.current || rerouting.current) {
      syncAgain.current = true;
      return;
    }
    const route = routeRef.current;
    const index = current.targets.indexOf(u.targetId ?? "");
    const first = index >= 0 ? index : current.targets.length;
    const wanted = pendingIds(route);
    const have = current.targets.slice(first);
    if (wanted.length === have.length && wanted.every((id, i) => id === have[i])) return;

    syncing.current = true;
    clearTimeout(retryTimer.current);
    setTrip((t) => (t ? { ...t, rerouting: true } : t));
    try {
      const request = remainingRequest(route, here, lastHeading.current);
      if (!request) {
        // Não sobrou nada a visitar: a viagem acabou.
        await finishNow(null);
        return;
      }
      const plan = await planRoute(request);
      const legs = legsOf(plan, here, route);
      const { stops, finalPlace } = pendingTargets(plan, route);
      await tripReplace(stops, finalPlace, legs, route.done);
      const ids = [...stops.map((p) => p.id), ...(finalPlace ? [finalPlace.id] : [])];
      const asRoute = legs.map((l) => ({ coordinates: l.line, seconds: l.seconds, meters: l.meters }));
      setTrip((t) =>
        t ? { ...t, targets: [...t.targets.slice(0, first), ...ids], legs: [...t.legs.slice(0, first), ...asRoute] } : t,
      );
    } catch {
      // sem rede: tenta de novo daqui a pouco, enquanto a lista da tela e a do motor divergirem
      retryTimer.current = setTimeout(() => void resync(), 8000);
    } finally {
      syncing.current = false;
      setTrip((t) => (t ? { ...t, rerouting: false } : t));
      if (syncAgain.current) {
        syncAgain.current = false;
        void resync();
      }
    }
  }, [finishNow, routeRef]);

  const tick = useCallback(async () => {
    if (!active.current) return;
    if (busy.current) {
      pendingTick.current = true;
      return;
    }
    busy.current = true;
    pendingTick.current = false;
    try {
      const sim = car.current?.step();
      const live = watched.current;
      const fresh = live !== null && Date.now() - live.receivedAt < WATCH_STALE_MS;
      if (!sim && fresh && live.position.at !== undefined && live.position.at === lastFixAt.current) return; // nada novo
      const position: DevicePosition = sim
        ? { lat: sim.lat, lng: sim.lng, accuracy: 5 }
        : fresh
          ? live.position
          : await deviceLocation();
      failures.current = 0;
      lastPosition.current = position;
      const at = position.at ?? Date.now();
      lastFixAt.current = at;
      const update = await tripFix({
        lat: position.lat,
        lng: position.lng,
        accuracy: position.accuracy ?? 50,
        at,
        heading: position.heading ?? null,
      });
      if (!active.current) return;
      lastHeading.current = update.heading ?? lastHeading.current;
      setTrip((t) =>
        t
          ? {
              ...t,
              update,
              arrivedId: update.status === "arrived" ? (update.arrived?.id ?? t.arrivedId) : null,
            }
          : t,
      );
      if (update.arrived) handlersRef.current.onArrive(update.arrived.id, update.arrived.last);
      if (update.status === "finished") await finishNow(update.summary);
      else if (update.reroute) void reroute(position);
    } catch {
      failures.current += 1;
      if (failures.current >= MAX_GPS_FAILURES && active.current) {
        failures.current = 0;
        stopLoop();
        void tripPause(Date.now()).catch(() => null);
        setTrip((t) => (t ? { ...t, update: t.update ? { ...t.update, status: "paused" } : t.update } : t));
        handlersRef.current.onGpsLost();
      }
    } finally {
      busy.current = false;
      if (pendingTick.current && active.current) {
        pendingTick.current = false;
        void tick();
      }
    }
  }, [finishNow, reroute, stopLoop]);

  const startLoop = useCallback(() => {
    active.current = true;
    clearInterval(timer.current);
    const interval = car.current ? SIM_INTERVAL_MS : isWatchPlatform ? WATCH_POLL_MS : POLL_MS;
    timer.current = setInterval(() => void tick(), interval);
    if (!car.current && !watching.current) {
      watching.current = true;
      void watchDevicePosition((position) => {
        watched.current = { position, receivedAt: Date.now() };
        void tick();
      }).then((stop) => {
        // Parou (ou a viagem acabou) enquanto a leitura contínua começava: solta já.
        if (stop && watching.current) stopWatch.current = stop;
        else if (stop) stop();
        else watching.current = false;
      });
    }
    void tick();
  }, [tick]);

  /** Lê a posição, planeja o que falta a partir dela e começa a acompanhar. */
  const start = useCallback(async (simulateKmh?: number): Promise<StartResult> => {
    let here: DevicePosition;
    car.current = null;
    if (simulateKmh !== undefined) {
      // Viagem de teste: sai do início da rota, sem usar o GPS.
      const origin = routeRef.current.start;
      if (!origin) return "nothing";
      here = { lat: origin.lat, lng: origin.lng, accuracy: 5 };
    } else {
      try {
        here = await deviceLocation();
      } catch {
        return "gps";
      }
    }
    try {
      const route = routeRef.current;
      const request = remainingRequest(route, here, null);
      if (!request) return "nothing";
      lastPosition.current = here;
      const plan = await planRoute(request);
      const setup = buildTripSetup(route, plan, here, Date.now());
      if (!setup) return "nothing";
      await tripStart(setup);
      failures.current = 0;
      if (simulateKmh !== undefined) {
        car.current = new SimCar(
          setup.legs.flatMap((l) => l.line),
          simulateKmh,
        );
      }
      setTrip({
        update: null,
        rerouting: false,
        arrivedId: null,
        summary: null,
        legs: setup.legs.map((l) => ({ coordinates: l.line, seconds: l.seconds, meters: l.meters })),
        targets: [...setup.stops.map((p) => p.id), ...(setup.finalPlace ? [setup.finalPlace.id] : [])],
        simulated: simulateKmh !== undefined,
        speedKmh: simulateKmh ?? 0,
        initial: setup.legs.map((l, i) => ({ seconds: l.seconds, meters: l.meters, dwellSeconds: (setup.stops[i]?.dwellMinutes ?? 0) * 60 })),
        stopsPlanned: setup.stops.length,
      });
      startLoop();
      return "ok";
    } catch {
      return "failed";
    }
  }, [routeRef, startLoop]);

  const pause = useCallback(async () => {
    stopLoop();
    await tripPause(Date.now()).catch(() => null);
    setTrip((t) => (t && t.update ? { ...t, update: { ...t.update, status: "paused" } } : t));
  }, [stopLoop]);

  const resume = useCallback(async () => {
    await tripResume(Date.now()).catch(() => null);
    setTrip((t) => (t && t.update ? { ...t, update: { ...t.update, status: "running" }, arrivedId: null } : t));
    startLoop();
  }, [startLoop]);

  /** Resposta a "Seguindo para a próxima parada?". */
  const answerLeave = useCallback(
    async (yes: boolean) => {
      await dismissLeaveAlert();
      await tripAnswerLeave(yes, Date.now()).catch(() => null);
      setTrip((t) =>
        t && t.update
          ? { ...t, update: { ...t.update, leavePrompt: false, status: yes ? "running" : t.update.status }, arrivedId: yes ? null : t.arrivedId }
          : t,
      );
      if (yes && lastPosition.current) {
        void reroute(lastPosition.current);
      }
    },
    [reroute],
  );

  /** Encerra antes do fim e mostra as estatísticas. */
  const end = useCallback(async () => {
    await finishNow(null);
  }, [finishNow]);

  /** Muda a velocidade do carro de teste. */
  const setSpeed = useCallback((kmh: number) => {
    if (car.current) car.current.speedKmh = kmh;
    setTrip((t) => (t ? { ...t, speedKmh: kmh } : t));
  }, []);

  /** Fecha as estatísticas e volta à tela de planejamento. */
  const dismiss = useCallback(() => {
    car.current = null;
    clearTimeout(retryTimer.current);
    stopLoop();
    setTrip(null);
  }, [stopLoop]);

  return { trip, start, pause, resume, end, dismiss, setSpeed, answerLeave, resync };
}
