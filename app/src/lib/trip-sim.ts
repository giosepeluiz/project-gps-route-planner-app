/**
 * Viagem de teste (só em desenvolvimento): um carro de mentira anda pela linha
 * da rota a velocidade constante e gera leituras de GPS como as de verdade,
 * para testar o modo viagem inteiro sem sair de casa. Quem decide tudo
 * (chegada, desvio, estatísticas) continua sendo o motor.
 */
import { distanceMeters } from "./route";

/** Velocidade padrão do carro de teste e as opções (km/h). */
export const SIM_SPEED_KMH = 150;
export const SIM_SPEEDS_KMH = [30, 50, 70, 90, 120, 150, 200, 300] as const;
/** Uma leitura por segundo, como o GPS do celular. */
export const SIM_INTERVAL_MS = 1000;

type LngLat = [number, number];

/** Ponto a `meters` do começo da linha; no fim, para no último ponto. */
export function pointAlong(path: readonly LngLat[], meters: number): { lat: number; lng: number; atEnd: boolean } {
  if (path.length === 0) return { lat: 0, lng: 0, atEnd: true };
  let left = Math.max(0, meters);
  for (let i = 1; i < path.length; i++) {
    const a = path[i - 1];
    const b = path[i];
    const d = distanceMeters({ lat: a[1], lng: a[0] }, { lat: b[1], lng: b[0] });
    if (d > 0 && left <= d) {
      const k = left / d;
      return { lng: a[0] + (b[0] - a[0]) * k, lat: a[1] + (b[1] - a[1]) * k, atEnd: false };
    }
    left -= d;
  }
  const last = path[path.length - 1];
  return { lng: last[0], lat: last[1], atEnd: true };
}

/** O carro de teste: guarda quanto já andou e anda `speedKmh` por segundo real. */
export class SimCar {
  private meters = 0;
  private last = Date.now();

  constructor(
    private readonly path: readonly LngLat[],
    public speedKmh: number,
  ) {}

  step(now = Date.now()): { lat: number; lng: number; atEnd: boolean } {
    const seconds = Math.max(0, (now - this.last) / 1000);
    this.last = now;
    this.meters += (this.speedKmh / 3.6) * seconds;
    return pointAlong(this.path, this.meters);
  }
}
