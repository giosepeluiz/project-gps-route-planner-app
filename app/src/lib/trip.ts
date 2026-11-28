import type { DevicePosition, PlanRequest, PlanResponse, TripLeg, TripPlace, TripSetup } from "./engine";
import { distanceMeters, type Place, type RouteState } from "./route";

/** Último ponto da rota: o início em ida e volta, o fim escolhido, ou nenhum (termina na última parada). */
export function finalPlaceOf(r: RouteState): Place | null {
  if (r.endSame) return r.start;
  return r.end;
}

/** Paradas que ainda não foram concluídas, na ordem da lista. */
export function pendingStops(r: RouteState): Place[] {
  const done = new Set(r.done);
  return r.stops.filter((s) => !done.has(s.id));
}

const tripPlace = (p: Place): TripPlace => ({ id: p.id, lat: p.lat, lng: p.lng, dwellMinutes: p.dwellMinutes });

/**
 * Pedido ao motor para o que falta, saindo de onde o carro está: as paradas
 * pendentes ficam travadas na ordem em que estão (a ordem não muda no meio da viagem).
 */
export function remainingRequest(r: RouteState, here: DevicePosition, heading: number | null): PlanRequest | null {
  const pending = pendingStops(r);
  const final = finalPlaceOf(r);
  if (pending.length === 0 && !final) return null;
  return {
    start: { id: "aqui", lat: here.lat, lng: here.lng },
    stops: pending.map((p) => ({ id: p.id, lat: p.lat, lng: p.lng, dwellMin: p.dwellMinutes })),
    end: final ? { id: final.id, lat: final.lat, lng: final.lng } : null,
    roundTrip: false,
    locks: Object.fromEntries(pending.map((p, i) => [p.id, i])),
    mode: "depart",
    atMs: null,
    heading,
  };
}

/** Um trecho por destino, com a linha pelas ruas (ou a reta, sem ela). */
export function legsOf(plan: PlanResponse, here: DevicePosition, r: RouteState): TripLeg[] {
  const pending = pendingStops(r);
  const byId = new Map(pending.map((p) => [p.id, p]));
  const final = finalPlaceOf(r);
  const targets: Place[] = [...plan.order.map((id) => byId.get(id)).filter((p): p is Place => !!p), ...(final ? [final] : [])];
  let previous: { lat: number; lng: number } = here;
  return targets.map((target, i) => {
    const street = plan.streetLegs?.[i];
    const meters = street?.meters ?? distanceMeters(previous, target) * 1.4;
    const straight = !street?.coordinates.length;
    // O serviço de rotas cola o ponto de saída na rua mais próxima, às vezes a dezenas de metros do
    // carro. Sem o trecho até a rua, o carro já nasceria "fora da rota" e o app recalcularia sem parar.
    const withConnector: [number, number][] | null =
      street?.coordinates.length && i === 0 ? [[here.lng, here.lat], ...street.coordinates] : null;
    const line: [number, number][] = withConnector
      ? withConnector
      : street?.coordinates.length
        ? street.coordinates
        : [
          [previous.lng, previous.lat],
          [target.lng, target.lat],
        ];
    previous = target;
    return { line, seconds: plan.legSeconds[i] ?? meters / 10, meters, straight };
  });
}

/** Destinos pendentes na ordem do plano: as paradas e, no fim, o ponto final. */
export function pendingTargets(plan: PlanResponse, r: RouteState): { stops: TripPlace[]; finalPlace: TripPlace | null } {
  const byId = new Map(pendingStops(r).map((p) => [p.id, p]));
  const final = finalPlaceOf(r);
  return {
    stops: plan.order.map((id) => byId.get(id)).filter((p): p is Place => !!p).map(tripPlace),
    finalPlace: final ? tripPlace(final) : null,
  };
}

/** Ids dos destinos que faltam segundo a lista da tela: as paradas pendentes e o ponto final. */
export function pendingIds(r: RouteState): string[] {
  const final = finalPlaceOf(r);
  return [...pendingStops(r).map((p) => p.id), ...(final ? [final.id] : [])];
}

/** O que a viagem começa acompanhando, a partir do plano feito da posição atual. */
export function buildTripSetup(r: RouteState, plan: PlanResponse, here: DevicePosition, now: number): TripSetup | null {
  const byId = new Map(pendingStops(r).map((p) => [p.id, p]));
  const stops = plan.order.map((id) => byId.get(id)).filter((p): p is Place => !!p);
  const final = finalPlaceOf(r);
  if (stops.length === 0 && !final) return null;
  const legs = legsOf(plan, here, r);
  return {
    stops: stops.map(tripPlace),
    finalPlace: final ? tripPlace(final) : null,
    legs,
    baseline: {
      seconds: plan.totalSeconds + plan.dwellSeconds,
      arriveAt: plan.arriveAtMs,
      meters: legs.reduce((sum, l) => sum + l.meters, 0),
    },
    startedAt: now,
  };
}
