import { useEffect, useRef, useState, type ReactNode } from "react";
import { createPortal } from "react-dom";
import { useCompact } from "../lib/use-compact";
import {
  LngLatBounds,
  Map as MapLibreMap,
  Marker,
  Popup,
  getVersion,
  setWorkerUrl,
  type ExpressionSpecification,
  type GeoJSONSource,
} from "maplibre-gl";
import "maplibre-gl/dist/maplibre-gl.css";
import type { RouteLeg } from "../lib/engine";
import { formatDuration, formatKm } from "../lib/format";
import { DONE_LEG_COLOR, legColor } from "../lib/leg-colors";
import { distanceMeters } from "../lib/route";

/** O mesmo estilo do site (OpenFreeMap Liberty, dados do OpenStreetMap). */
const STYLE_URL = "https://tiles.openfreemap.org/styles/liberty";
const STRAIGHT_COLOR = "#2563eb";
const LEG_LABEL_IMAGE = "rota-etiqueta";
const NAV_PITCH = 55;

/** O MapLibre 6 carrega o worker por URL: aponta para a cópia servida como arquivo estático (scripts/copy-maplibre-worker.mjs). */
setWorkerUrl(`/maplibre/maplibre-gl-worker.mjs?v=${getVersion()}`);

export interface MapPoint {
  id: string;
  lat: number;
  lng: number;
  /** `round` = início e fim no mesmo lugar (ida e volta). */
  kind: "start" | "end" | "round" | "stop";
  /** Número da parada. */
  n?: number;
  done?: boolean;
}

interface Props {
  points: MapPoint[];
  /** Linha reta entre os pontos, na ordem da visita ([lng, lat]). */
  path: [number, number][];
  /** Rota pelas ruas, um item por trecho, ou null. */
  legs: RouteLeg[] | null;
  /** Cor opcional de cada trecho (na viagem, preserva a cor original da parada). */
  legColors?: readonly string[];
  /** Segundos planejados (com trânsito) por trecho, para exibir nas etiquetas do traço. */
  legDurations?: readonly number[];
  /** IDs dos trechos concluídos (índices), que ficam cinza. */
  doneLegs: ReadonlySet<number>;
  /** Trecho em destaque (o do balão aberto): os outros ficam semitransparentes. */
  selectedLeg: number | null;
  /** Muda quando o mapa deve se reenquadrar (rota nova). */
  fitKey: string | null;
  /** Margem ocupada pelos blocos, em pixels. */
  padding: { top: number; right: number; bottom: number; left: number };
  /** Botão direito (ou toque longo): adiciona uma parada ali. */
  onContextAdd: (lat: number, lng: number) => void;
  /** Clique no mapa: pergunta o que fazer com o local. */
  onMapClick: (lat: number, lng: number) => void;
  /** Clique num pino da rota. */
  onPointClick: (id: string) => void;
  /** Clique num trecho: mostra distância e tempo. */
  onLegClick: (leg: number, lat: number, lng: number) => void;
  /** A tela preenche isto com a função que captura a imagem do mapa (JPEG em base64) para os relatórios. */
  captureRef?: { current: (() => Promise<string | null>) | null };
  /** Onde o carro está na viagem (e para onde aponta), ou null. `arrived`: parado numa parada (vira bandeira). */
  me: { lat: number; lng: number; heading: number | null; speedKmh?: number | null; arrived: boolean } | null;
  /** O mapa acompanha o carro, de perto e inclinado (3D). */
  follow: boolean;
  /** Na viagem ativa, corta o trecho percorrido acompanhando a animação da seta em tempo real. */
  tracking?: boolean;
  /** Com a viagem parada ou numa chegada, o mapa mostra tudo o que falta (visão geral). */
  overview: [number, number][] | null;
  /** Direção da viagem para cima (bússola ligada). */
  headingUp: boolean;
  onToggleHeadingUp: () => void;
  /** Texto do botão da bússola e do botão Centralizar. */
  compassLabel: string;
  recenterLabel?: string;
  /** Esconde o botão de girar (no celular ele fica nos botões do topo). */
  compassHidden?: boolean;
  /** Avisa a tela quando a pessoa tirou o mapa de centro durante a viagem (e recebe pedido de centralizar). */
  offCenter?: boolean;
  onOffCenterChange?: (off: boolean) => void;
  recenterNonce?: number;
  /** Na viagem: com o carro andando a câmera fica perto da seta (3D); parado por alguns segundos, abre visão geral (2D). */
  driving?: boolean;
  /** Muda ao seguir para outro destino: a câmera aproxima de novo da seta. */
  zoomKey?: string | null;
  /** Onde o balão está aberto, ou null. */
  popupAt: { lat: number; lng: number } | null;
  onPopupClose: () => void;
  /** Erro do mapa (estilo, rede, WebGL): a tela mostra o texto em vez de ficar em branco. */
  onError?: (message: string) => void;
  /** Conteúdo do balão (vai para dentro do popup do mapa). */
  children?: ReactNode;
}

/** Ponto no meio da linha, medido pelo comprimento (é onde fica a etiqueta do trecho). */
function midpointOf(line: [number, number][]): [number, number] | null {
  if (line.length === 0) return null;
  const lengths: number[] = [];
  let total = 0;
  for (let i = 1; i < line.length; i++) {
    const d = distanceMeters({ lat: line[i - 1][1], lng: line[i - 1][0] }, { lat: line[i][1], lng: line[i][0] });
    lengths.push(d);
    total += d;
  }
  let left = total / 2;
  for (let i = 0; i < lengths.length; i++) {
    if (left <= lengths[i] || i === lengths.length - 1) {
      const k = lengths[i] > 0 ? Math.min(1, left / lengths[i]) : 0;
      return [line[i][0] + (line[i + 1][0] - line[i][0]) * k, line[i][1] + (line[i + 1][1] - line[i][1]) * k];
    }
    left -= lengths[i];
  }
  return line[0];
}

/**
 * Fundo da etiqueta (igual ao site): retângulo arredondado em SDF que o MapLibre estica
 * em volta do texto e pinta com a cor exata do trecho, com texto branco por cima.
 */
function labelImage(): { width: number; height: number; data: Uint8ClampedArray } {
  const size = 24;
  const radius = 7;
  const data = new Uint8ClampedArray(size * size * 4);
  for (let y = 0; y < size; y++) {
    for (let x = 0; x < size; x++) {
      const dx = Math.max(radius - x - 0.5, 0, x + 0.5 - (size - radius));
      const dy = Math.max(radius - y - 0.5, 0, y + 0.5 - (size - radius));
      const inside = Math.hypot(dx, dy) <= radius ? 255 : 0;
      data.set([255, 255, 255, inside], (y * size + x) * 4);
    }
  }
  return { width: size, height: size, data };
}

/**
 * Arredonda vértices ainda angulosos (ex.: rotas salvas antigas ou junção inicial na viagem)
 * com arcos quadráticos limitados a 12 m; trechos já suavizados pelo motor não mudam.
 */
function smoothCorners(coords: [number, number][]): [number, number][] {
  if (coords.length < 3 || coords.length > 6000) return coords;
  const out: [number, number][] = [coords[0]];
  const rad = Math.PI / 180;
  for (let i = 1; i < coords.length - 1; i++) {
    const p0 = coords[i - 1];
    const p1 = coords[i];
    const p2 = coords[i + 1];
    const d1 = distanceMeters({ lat: p0[1], lng: p0[0] }, { lat: p1[1], lng: p1[0] });
    const d2 = distanceMeters({ lat: p1[1], lng: p1[0] }, { lat: p2[1], lng: p2[0] });
    if (d1 < 2 || d2 < 2) {
      out.push(p1);
      continue;
    }
    const cosLat = Math.cos(p1[1] * rad);
    const v1x = (p1[0] - p0[0]) * cosLat;
    const v1y = p1[1] - p0[1];
    const v2x = (p2[0] - p1[0]) * cosLat;
    const v2y = p2[1] - p1[1];
    const n1 = Math.hypot(v1x, v1y);
    const n2 = Math.hypot(v2x, v2y);
    const dot = n1 > 0 && n2 > 0 ? Math.max(-1, Math.min(1, (v1x * v2x + v1y * v2y) / (n1 * n2))) : 1;
    const turnDeg = (Math.acos(dot) * 180) / Math.PI;
    if (turnDeg < 24 || turnDeg > 165) {
      out.push(p1);
      continue;
    }
    const r = Math.min(Math.min(d1, d2) * 0.35, 12);
    const tIn = 1 - r / d1;
    const tOut = r / d2;
    const ax = p0[0] + (p1[0] - p0[0]) * tIn;
    const ay = p0[1] + (p1[1] - p0[1]) * tIn;
    const bx = p1[0] + (p2[0] - p1[0]) * tOut;
    const by = p1[1] + (p2[1] - p1[1]) * tOut;
    for (let s = 0; s <= 4; s++) {
      const t = s / 4;
      const u = 1 - t;
      out.push([u * u * ax + 2 * u * t * p1[0] + t * t * bx, u * u * ay + 2 * u * t * p1[1] + t * t * by]);
    }
  }
  out.push(coords[coords.length - 1]);
  return out;
}

interface LegFeature {
  type: "Feature";
  properties: { color: string; leg: number };
  geometry: { type: "LineString"; coordinates: [number, number][] };
}

/**
 * Projeta a posição animada `[lng, lat]` no trecho ativo da rota e devolve o ponto colado
 * na via (se estiver a até 55 m) mais a linha cortada exatamente a partir da seta, sem recuar.
 */
function trimActiveLeg(
  coords: [number, number][],
  pos: [number, number],
  minAlongM: number,
): { snapped: [number, number] | null; alongM: number; trimmed: [number, number][] } {
  if (coords.length < 2) return { snapped: null, alongM: minAlongM, trimmed: coords };
  const rad = Math.PI / 180;
  const cosLat = Math.cos(pos[1] * rad);
  const mPerDegLat = 111_195;
  const mPerDegLng = 111_195 * cosLat;

  let acc = 0;
  let bestDist = Infinity;
  let bestPoint: [number, number] = coords[0];
  let bestIdx = 0;
  let bestAlong = 0;

  for (let i = 0; i < coords.length - 1; i++) {
    const a = coords[i];
    const b = coords[i + 1];
    const dx = (b[0] - a[0]) * mPerDegLng;
    const dy = (b[1] - a[1]) * mPerDegLat;
    const segLen = Math.hypot(dx, dy);
    if (segLen < 0.05) continue;

    // Só procura perto ou à frente do que o carro já percorreu (com 15 m de margem).
    if (acc + segLen < minAlongM - 15) {
      acc += segLen;
      continue;
    }

    const px = (pos[0] - a[0]) * mPerDegLng;
    const py = (pos[1] - a[1]) * mPerDegLat;
    const t = Math.max(0, Math.min(1, (px * dx + py * dy) / (segLen * segLen)));
    const projX = dx * t;
    const projY = dy * t;
    const dist = Math.hypot(px - projX, py - projY);
    const along = acc + segLen * t;

    if (dist < bestDist) {
      bestDist = dist;
      bestPoint = [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
      bestIdx = i;
      bestAlong = along;
    }
    acc += segLen;
  }

  if (bestDist > 55) {
    return { snapped: null, alongM: minAlongM, trimmed: coords };
  }

  const effectiveAlong = Math.max(minAlongM, bestAlong);
  // Se o ruído ficou alguns metros atrás de minAlongM, avança até minAlongM na própria polilinha.
  if (effectiveAlong > bestAlong + 0.2) {
    let walk = 0;
    for (let i = 0; i < coords.length - 1; i++) {
      const a = coords[i];
      const b = coords[i + 1];
      const segLen = Math.hypot((b[0] - a[0]) * mPerDegLng, (b[1] - a[1]) * mPerDegLat);
      if (walk + segLen >= effectiveAlong && segLen > 0) {
        const k = Math.min(1, Math.max(0, (effectiveAlong - walk) / segLen));
        const held: [number, number] = [a[0] + (b[0] - a[0]) * k, a[1] + (b[1] - a[1]) * k];
        return { snapped: held, alongM: effectiveAlong, trimmed: [held, ...coords.slice(i + 1)] };
      }
      walk += segLen;
    }
  }

  return {
    snapped: bestPoint,
    alongM: effectiveAlong,
    trimmed: [bestPoint, ...coords.slice(bestIdx + 1)],
  };
}

/**
 * Direção (graus, 0 = norte) da rota logo à frente do primeiro ponto de `coords`: olha ~14 m adiante
 * e não o primeiro segmento, para a seta não "tremer" em vértices muito próximos. Null se não houver rota.
 */
function aheadBearing(coords: [number, number][], lookM = 14): number | null {
  if (coords.length < 2) return null;
  const start = coords[0];
  const cosLat = Math.cos((start[1] * Math.PI) / 180);
  let walked = 0;
  let prev = start;
  let target: [number, number] | null = null;
  for (let i = 1; i < coords.length; i++) {
    const p = coords[i];
    const dx = (p[0] - prev[0]) * 111_195 * cosLat;
    const dy = (p[1] - prev[1]) * 111_195;
    const len = Math.hypot(dx, dy);
    if (len > 0.01 && walked + len >= lookM) {
      const k = (lookM - walked) / len;
      target = [prev[0] + (p[0] - prev[0]) * k, prev[1] + (p[1] - prev[1]) * k];
      break;
    }
    walked += len;
    prev = p;
  }
  const end = target ?? coords[coords.length - 1];
  const dx = (end[0] - start[0]) * 111_195 * cosLat;
  const dy = (end[1] - start[1]) * 111_195;
  if (Math.hypot(dx, dy) < 0.5) return null;
  return ((Math.atan2(dx, dy) * 180) / Math.PI + 360) % 360;
}

/** Zoom da viagem: bem perto no celular (a seta fica grande e a rua legível de longe), mais aberto no computador. */
const NAV_ZOOM_COMPACT = 18.6;
const NAV_ZOOM_DESKTOP = 16.5;

/** Tamanho da seta conforme o zoom: pequena com o mapa aberto, grande bem perto (como no site). */
const arrowSize = (zoom: number) => Math.round(Math.min(76, Math.max(30, 30 + (zoom - 13) * 8)));

/** Espessura da linha da rota conforme o zoom: o MapLibre interpola, e o traço engrossa ao aproximar. */
const STREET_WIDTH: ExpressionSpecification = ["interpolate", ["exponential", 1.6], ["zoom"], 10, 4, 14, 5.5, 16, 8.5, 18, 15, 20, 25];
const CASING_WIDTH: ExpressionSpecification = ["interpolate", ["exponential", 1.6], ["zoom"], 10, 7, 14, 8.5, 16, 13, 18, 22, 20, 36];

/** A seta do site (azul com contorno branco e sombra) e a bandeira de chegada. */
const ARROW_SVG =
  '<svg viewBox="0 0 40 40" width="40" height="40" aria-hidden="true"><defs><filter id="sombra-seta" x="-30%" y="-30%" width="160%" height="160%"><feDropShadow dx="0" dy="1.5" stdDeviation="1.6" flood-color="#000" flood-opacity=".35"/></filter></defs><circle cx="20" cy="20" r="17" fill="#1a73e8" fill-opacity=".16"/><path d="M20 6.5 L30.5 31 L20 25.4 L9.5 31 Z" fill="#1a73e8" stroke="#ffffff" stroke-width="2.6" stroke-linejoin="round" filter="url(#sombra-seta)"/></svg>';
const GOAL_SVG =
  '<svg viewBox="0 0 40 40" width="40" height="40" aria-hidden="true"><circle cx="20" cy="20" r="17" fill="#16a34a" stroke="#ffffff" stroke-width="3"/><path d="M14 30V10.5" stroke="#ffffff" stroke-width="2.6" stroke-linecap="round"/><path d="M14.5 11h12.5l-3 4.5 3 4.5H14.5z" fill="#ffffff"/><path d="M17.5 11h3v3h-3zM23.5 11h3v3h-3zM20.5 14h3v3h-3zM14.5 14h3v3h-3zM17.5 17h3v3h-3zM23.5 17h1.7l-1.7-2.5z" fill="#16a34a"/></svg>';

const reduceMotion = () => window.matchMedia("(prefers-reduced-motion: reduce)").matches;

function pinElement(point: MapPoint): HTMLElement {
  const el = document.createElement("div");
  const letter = point.kind === "start" || point.kind === "round" ? "A" : point.kind === "end" ? "B" : String(point.n ?? "");
  const bg = point.kind === "stop" ? (point.done ? "#78716c" : "#2456d6") : "#1c1b19";
  el.textContent = letter;
  el.setAttribute("role", "img");
  el.style.cssText = `width:28px;height:28px;border-radius:50%;background:${bg};color:#fff;border:2.5px solid #fff;
    display:grid;place-items:center;font:600 13px system-ui,sans-serif;box-shadow:0 1px 4px rgb(0 0 0/.4);`;
  return el;
}

/**
 * O mapa do site: mesmas linhas por trecho, etiquetas com pílula colorida e texto branco,
 * mesmos pinos A, B e números, e transições suaves 2D ↔ 3D durante a viagem.
 */
export function MapView({
  points,
  path,
  legs,
  legColors,
  legDurations,
  doneLegs,
  selectedLeg,
  fitKey,
  padding,
  onContextAdd,
  onMapClick,
  onPointClick,
  onLegClick,
  captureRef,
  me,
  follow,
  tracking = false,
  overview,
  headingUp,
  onToggleHeadingUp,
  compassLabel,
  recenterLabel = "Centralizar",
  compassHidden = false,
  offCenter = false,
  onOffCenterChange,
  recenterNonce = 0,
  driving = true,
  zoomKey = null,
  popupAt,
  onPopupClose,
  onError,
  children,
}: Props) {
  const container = useRef<HTMLDivElement>(null);
  const map = useRef<MapLibreMap | null>(null);
  const loaded = useRef(false);
  const markers = useRef<Marker[]>([]);
  const smoothedFeaturesRef = useRef<LegFeature[]>([]);
  const progressAlongRef = useRef(0);
  const lastLegsIdentityRef = useRef<RouteLeg[] | null>(null);

  const latest = useRef({
    points,
    path,
    legs,
    legColors,
    legDurations,
    doneLegs,
    fitKey,
    padding,
    onContextAdd,
    onMapClick,
    onPointClick,
    onLegClick,
    onPopupClose,
    onError,
    onOffCenterChange,
  });
  latest.current = {
    points,
    path,
    legs,
    legColors,
    legDurations,
    doneLegs,
    fitKey,
    padding,
    onContextAdd,
    onMapClick,
    onPointClick,
    onLegClick,
    onPopupClose,
    onError,
    onOffCenterChange,
  };
  /** Conteúdo do balão: o React desenha aqui dentro e o popup do mapa o carrega. */
  const [popupEl] = useState(() => document.createElement("div"));

  const trackingRef = useRef(tracking);
  trackingRef.current = tracking;
  const offCenterRef = useRef(offCenter);
  offCenterRef.current = offCenter;

  const setOffCenter = (next: boolean) => {
    if (offCenterRef.current === next) return;
    offCenterRef.current = next;
    latest.current.onOffCenterChange?.(next);
  };

  /** Põe os dados atuais nas camadas e nos pinos. */
  const draw = () => {
    const m = map.current;
    if (!m || !loaded.current) return;
    const { points, path, legs, legColors: colors, legDurations: durations, doneLegs } = latest.current;

    if (lastLegsIdentityRef.current !== legs) {
      lastLegsIdentityRef.current = legs;
      progressAlongRef.current = 0;
    }

    // Igual ao site: retas pontilhadas discretas por baixo e traçado colorido pelas ruas por cima.
    (m.getSource("straight") as GeoJSONSource | undefined)?.setData({
      type: "Feature",
      properties: {},
      geometry: { type: "LineString", coordinates: path },
    });
    if (m.getLayer("straight")) {
      m.setPaintProperty("straight", "line-width", legs ? 2.5 : 3.5);
      m.setPaintProperty("straight", "line-opacity", legs ? 0.55 : 0.85);
    }

    const features: LegFeature[] = (legs ?? []).flatMap((leg, i) =>
      leg.coordinates.length < 2
        ? []
        : [
            {
              type: "Feature" as const,
              properties: {
                color: doneLegs.has(i) ? DONE_LEG_COLOR : (colors?.[i] ?? legColor(i)),
                leg: i,
              },
              geometry: { type: "LineString" as const, coordinates: smoothCorners(leg.coordinates) },
            },
          ],
    );
    smoothedFeaturesRef.current = features;

    // Se estiver acompanhando a viagem, aplica o corte suave já na posição atual da seta.
    let drawnFeatures = features;
    if (trackingRef.current && mePos.current && !meArrivedRef.current && features.length > 0) {
      const first = features[0];
      const cut = trimActiveLeg(first.geometry.coordinates, [mePos.current.lng, mePos.current.lat], progressAlongRef.current);
      progressAlongRef.current = cut.alongM;
      drawnFeatures = [
        { ...first, geometry: { ...first.geometry, coordinates: cut.trimmed } },
        ...features.slice(1),
      ];
    }

    (m.getSource("legs") as GeoJSONSource | undefined)?.setData({
      type: "FeatureCollection",
      features: drawnFeatures,
    });

    // Etiquetas no meio de cada trecho não concluído: fundo na cor do trecho e texto branco.
    (m.getSource("leg-labels") as GeoJSONSource | undefined)?.setData({
      type: "FeatureCollection",
      features: (legs ?? []).flatMap((leg, i) => {
        if (doneLegs.has(i) || leg.coordinates.length < 2) return [];
        const at = midpointOf(leg.coordinates);
        if (!at) return [];
        const seconds = durations?.[i] ?? leg.seconds;
        const color = colors?.[i] ?? legColor(i);
        return [
          {
            type: "Feature" as const,
            properties: {
              label: `${formatDuration(seconds)} · ${formatKm(leg.meters)}`,
              color,
              leg: i,
            },
            geometry: { type: "Point" as const, coordinates: at },
          },
        ];
      }),
    });

    markers.current.forEach((mk) => mk.remove());
    markers.current = points.map((p) => {
      const el = pinElement(p);
      el.style.cursor = "pointer";
      el.addEventListener("click", (e) => {
        e.stopPropagation();
        latest.current.onPointClick(p.id);
      });
      return new Marker({ element: el }).setLngLat([p.lng, p.lat]).addTo(m);
    });
  };

  useEffect(() => {
    if (!container.current) return;
    const instance = new MapLibreMap({
      container: container.current,
      style: STYLE_URL,
      center: [-30, 30],
      zoom: 1.6,
      attributionControl: { compact: true },
    });
    map.current = instance;

    instance.on("style.load", () => {
      instance.setProjection({ type: "globe" });
      instance.setSky({ "atmosphere-blend": ["interpolate", ["linear"], ["zoom"], 0, 1, 5, 1, 7, 0] });
    });

    const addPillImage = () => {
      if (!instance.hasImage(LEG_LABEL_IMAGE)) {
        instance.addImage(LEG_LABEL_IMAGE, labelImage(), {
          sdf: true,
          stretchX: [[8, 16]],
          stretchY: [[8, 16]],
          content: [6, 5, 18, 19],
          pixelRatio: 2,
        });
      }
    };
    instance.on("styleimagemissing", (e) => {
      if (e.id === LEG_LABEL_IMAGE) addPillImage();
    });

    instance.on("load", () => {
      const empty = { type: "FeatureCollection" as const, features: [] };
      addPillImage();
      instance.addSource("straight", { type: "geojson", data: empty });
      instance.addSource("legs", { type: "geojson", data: empty });
      instance.addSource("leg-labels", { type: "geojson", data: empty });
      instance.addLayer({
        id: "straight",
        type: "line",
        source: "straight",
        layout: { "line-cap": "round", "line-join": "round" },
        paint: { "line-color": STRAIGHT_COLOR, "line-width": 3, "line-dasharray": [1.5, 2.2], "line-opacity": 0.75 },
      });
      instance.addLayer({
        id: "legs-casing",
        type: "line",
        source: "legs",
        layout: { "line-cap": "round", "line-join": "round", "line-sort-key": ["-", 1000, ["get", "leg"]] },
        paint: { "line-color": "#ffffff", "line-width": CASING_WIDTH, "line-opacity": 0.9 },
      });
      instance.addLayer({
        id: "legs",
        type: "line",
        source: "legs",
        layout: { "line-cap": "round", "line-join": "round", "line-sort-key": ["-", 1000, ["get", "leg"]] },
        paint: { "line-color": ["get", "color"], "line-width": STREET_WIDTH },
      });
      instance.addLayer({
        id: "leg-labels",
        type: "symbol",
        source: "leg-labels",
        layout: {
          "text-variable-anchor": ["center", "top", "bottom", "left", "right"],
          "text-radial-offset": 1.1,
          "text-field": ["get", "label"],
          "text-font": ["Noto Sans Bold"],
          "text-size": 12,
          "text-rotation-alignment": "viewport",
          "text-pitch-alignment": "viewport",
          "icon-image": LEG_LABEL_IMAGE,
          "icon-text-fit": "both",
          "icon-text-fit-padding": [3, 7, 3, 7],
          "icon-rotation-alignment": "viewport",
          "icon-pitch-alignment": "viewport",
          "text-allow-overlap": false,
          "icon-allow-overlap": false,
          "symbol-sort-key": ["get", "leg"],
        },
        paint: {
          "text-color": "#ffffff",
          "icon-color": ["get", "color"],
          "text-opacity": 1,
          "icon-opacity": 1,
          "text-opacity-transition": { duration: 480, delay: 0 },
          "icon-opacity-transition": { duration: 480, delay: 0 },
        },
      });
      loaded.current = true;
      draw();
      syncLabelOpacity(instance);
    });

    if (captureRef) {
      captureRef.current = () =>
        new Promise((resolve) => {
          const { points, legs } = latest.current;
          const camera = { center: instance.getCenter(), zoom: instance.getZoom(), bearing: instance.getBearing(), pitch: instance.getPitch() };
          const bounds = new LngLatBounds();
          points.forEach((p) => bounds.extend([p.lng, p.lat]));
          legs?.forEach((leg) => leg.coordinates.forEach((c) => bounds.extend(c)));
          if (bounds.isEmpty()) return resolve(null);
          let settled = false;
          const finish = (value: string | null) => {
            if (settled) return;
            settled = true;
            instance.setProjection({ type: "globe" });
            instance.jumpTo(camera);
            resolve(value);
          };
          instance.setProjection({ type: "mercator" });
          instance.fitBounds(bounds, { padding: 48, duration: 0, maxZoom: 15 });
          const take = () => {
            instance.once("render", () => {
              try {
                const url = instance.getCanvas().toDataURL("image/jpeg", 0.85);
                finish(url.split(",")[1] ?? null);
              } catch {
                finish(null);
              }
            });
            instance.triggerRepaint();
          };
          instance.once("idle", take);
          window.setTimeout(() => finish(null), 5000);
        });
    }

    // Qualquer gesto manual da pessoa durante a viagem libera a câmera e exibe o botão Centralizar.
    const onUserGesture = (e: { originalEvent?: Event }) => {
      if (e.originalEvent && followRef.current) {
        setOffCenter(true);
      }
    };
    instance.on("dragstart", onUserGesture);
    instance.on("rotatestart", onUserGesture);
    instance.on("pitchstart", onUserGesture);
    instance.on("zoomstart", (e) => {
      if ((e as { originalEvent?: Event }).originalEvent) {
        zoomTarget.current = null;
        if (followRef.current) setOffCenter(true);
      }
    });

    instance.on("contextmenu", (e) => latest.current.onContextAdd(e.lngLat.lat, e.lngLat.lng));
    instance.on("click", (e) => {
      const queryLayers = ["legs", ...(instance.getLayer("leg-labels") ? ["leg-labels"] : [])].filter((id) =>
        instance.getLayer(id),
      );
      const hit = queryLayers.length
        ? instance.queryRenderedFeatures(
            [
              [e.point.x - 6, e.point.y - 6],
              [e.point.x + 6, e.point.y + 6],
            ],
            { layers: queryLayers },
          )[0]
        : undefined;
      const leg = hit?.properties?.leg;
      if (typeof leg === "number") latest.current.onLegClick(leg, e.lngLat.lat, e.lngLat.lng);
      else latest.current.onMapClick(e.lngLat.lat, e.lngLat.lng);
    });
    instance.on("mousemove", (e) => {
      const queryLayers = ["legs", ...(instance.getLayer("leg-labels") ? ["leg-labels"] : [])].filter((id) =>
        instance.getLayer(id),
      );
      const over = queryLayers.length > 0 && instance.queryRenderedFeatures(e.point, { layers: queryLayers }).length > 0;
      instance.getCanvas().style.cursor = over ? "pointer" : "";
    });
    instance.on("error", (e) => latest.current.onError?.(String(e.error?.message ?? e.error ?? "erro do mapa")));
    if (!document.createElement("canvas").getContext("webgl2")) latest.current.onError?.("WebGL 2 indisponível neste aparelho");

    return () => {
      markers.current.forEach((mk) => mk.remove());
      markers.current = [];
      meMarker.current?.remove();
      meMarker.current = null;
      loaded.current = false;
      instance.remove();
      map.current = null;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const colorKey = legColors?.join(",") ?? "";
  const durKey = legDurations?.join(",") ?? "";
  useEffect(draw, [points, path, legs, doneLegs, colorKey, durKey, tracking]);

  // Fade-in / fade-out suave das etiquetas: somem na visão 3D em movimento e aparecem no panorama 2D.
  const hideLabels = Boolean(follow && driving && !me?.arrived);
  const syncLabelOpacity = (m: MapLibreMap) => {
    if (!m.getLayer("leg-labels")) return;
    const opacity = followRef.current && drivingRef.current && !meArrivedRef.current ? 0 : 1;
    m.setPaintProperty("leg-labels", "text-opacity", opacity);
    m.setPaintProperty("leg-labels", "icon-opacity", opacity);
  };
  useEffect(() => {
    const m = map.current;
    if (!m || !loaded.current || !m.getLayer("leg-labels")) return;
    const opacity = hideLabels ? 0 : 1;
    m.setPaintProperty("leg-labels", "text-opacity", opacity);
    m.setPaintProperty("leg-labels", "icon-opacity", opacity);
  }, [hideLabels]);

  // Com um trecho em destaque, os outros ficam semitransparentes.
  useEffect(() => {
    const m = map.current;
    if (!m || !loaded.current) return;
    const opacity: number | ExpressionSpecification = selectedLeg === null ? 1 : ["case", ["==", ["get", "leg"], selectedLeg], 1, 0.3];
    m.setPaintProperty("legs", "line-opacity", opacity);
    const casing: number | ExpressionSpecification = selectedLeg === null ? 0.9 : ["case", ["==", ["get", "leg"], selectedLeg], 0.9, 0.25];
    m.setPaintProperty("legs-casing", "line-opacity", casing);
  }, [selectedLeg, legs]);

  const meMarker = useRef<Marker | null>(null);
  const mePos = useRef<{ lng: number; lat: number; angle: number } | null>(null);
  const meAnim = useRef<{
    from: { lng: number; lat: number; angle: number };
    to: { lng: number; lat: number; angle: number };
    startedAt: number;
    lastFixAt: number;
    intervalMs: number;
    velLng: number;
    velLat: number;
    hasHeading: boolean;
    zoomUntil: number;
    lastFrameAt: number;
    lastLineAt: number;
  } | null>(null);
  const meFrame = useRef(0);
  const meArrivedRef = useRef(false);
  const followRef = useRef(follow);
  followRef.current = follow;
  const drivingRef = useRef(driving);
  drivingRef.current = driving;
  const headingUpRef = useRef(headingUp);
  headingUpRef.current = headingUp;
  const zoomBound = useRef(false);
  const followed = useRef(false);
  /** Zoom que a câmera busca na viagem; null depois que a pessoa ajusta o zoom com os dedos. */
  const zoomTarget = useRef<number | null>(null);
  const compactMap = useCompact();
  const navZoom = compactMap ? NAV_ZOOM_COMPACT : NAV_ZOOM_DESKTOP;
  const meLat = me?.lat;
  const meLng = me?.lng;
  const meHeading = me?.heading ?? null;
  const meSpeed = me?.speedKmh ?? null;
  const meArrived = me?.arrived ?? false;
  /** Câmera da viagem: de perto, inclinada, com a seta mais para baixo (mais caminho à frente). */
  const navPadding = { top: 170, right: 0, bottom: 50, left: 0 };

  useEffect(() => {
    const m = map.current;
    if (!m) return;
    if (meLat === undefined || meLng === undefined) {
      cancelAnimationFrame(meFrame.current);
      meFrame.current = 0;
      meMarker.current?.remove();
      meMarker.current = null;
      mePos.current = null;
      meAnim.current = null;
      progressAlongRef.current = 0;
      setOffCenter(false);
      if (followed.current) {
        followed.current = false;
        zoomTarget.current = null;
        m.easeTo({ pitch: 0, bearing: 0, duration: reduceMotion() ? 0 : 900 });
      }
      return;
    }
    meArrivedRef.current = meArrived;
    if (!meMarker.current) {
      const element = document.createElement("div");
      element.className = "pin-me";
      element.setAttribute("role", "img");
      element.style.width = `${arrowSize(m.getZoom())}px`;
      element.style.height = element.style.width;
      meMarker.current = new Marker({ element, rotationAlignment: "map", pitchAlignment: "map" }).setLngLat([meLng, meLat]).addTo(m);
      mePos.current = { lng: meLng, lat: meLat, angle: meHeading ?? 0 };
      if (!zoomBound.current) {
        zoomBound.current = true;
        m.on("zoom", () => {
          const el = meMarker.current?.getElement();
          if (!el) return;
          el.style.width = `${arrowSize(m.getZoom())}px`;
          el.style.height = el.style.width;
        });
      }
    }
    const element = meMarker.current.getElement();
    element.innerHTML = meArrived ? GOAL_SVG : ARROW_SVG;
    element.classList.toggle("pin-goal", meArrived);

    const now = performance.now();
    const cur = mePos.current ?? { lng: meLng, lat: meLat, angle: meHeading ?? 0 };
    const stepMeters = distanceMeters({ lat: cur.lat, lng: cur.lng }, { lat: meLat, lng: meLng });
    const from = stepMeters > 160 ? { lng: meLng, lat: meLat, angle: meHeading ?? cur.angle } : cur;
    let targetAngle = from.angle;
    if (meHeading !== null) {
      const delta = ((((meHeading - from.angle) % 360) + 540) % 360) - 180;
      targetAngle = from.angle + delta;
    }

    const prevAnim = meAnim.current;
    const rawDt = prevAnim ? now - prevAnim.lastFixAt : 1050;
    const clampedDt = Math.max(220, Math.min(2400, rawDt));
    const intervalMs = reduceMotion()
      ? 0
      : prevAnim && rawDt > 80 && rawDt < 4000
        ? prevAnim.intervalMs * 0.65 + clampedDt * 0.35
        : 1050;
    const canGlide =
      !meArrived && !reduceMotion() && intervalMs > 0 && stepMeters >= 0.8 && stepMeters <= 120 && (meSpeed === null || meSpeed >= 2.5);

    meAnim.current = {
      from,
      to: { lng: meLng, lat: meLat, angle: targetAngle },
      startedAt: now,
      lastFixAt: now,
      intervalMs: intervalMs > 0 ? intervalMs * 1.04 : 0,
      velLng: canGlide ? (meLng - from.lng) / intervalMs : 0,
      velLat: canGlide ? (meLat - from.lat) / intervalMs : 0,
      hasHeading: meHeading !== null,
      zoomUntil: prevAnim?.zoomUntil ?? 0,
      lastFrameAt: prevAnim?.lastFrameAt ?? now,
      lastLineAt: prevAnim?.lastLineAt ?? 0,
    };

    if (follow && driving) followed.current = true;

    if (meFrame.current === 0) {
      const loop = (frameNow: number) => {
        const anim = meAnim.current;
        const mapInst = map.current;
        const marker = meMarker.current;
        if (!anim || !mapInst || !marker) {
          meFrame.current = 0;
          return;
        }
        const frameDt = Math.max(1, Math.min(64, frameNow - anim.lastFrameAt));
        anim.lastFrameAt = frameNow;
        const elapsed = Math.max(0, frameNow - anim.startedAt);
        let lng: number;
        let lat: number;
        let angle: number;
        if (anim.intervalMs <= 0) {
          lng = anim.to.lng;
          lat = anim.to.lat;
          angle = anim.to.angle;
        } else if (elapsed <= anim.intervalMs) {
          const k = elapsed / anim.intervalMs;
          lng = anim.from.lng + (anim.to.lng - anim.from.lng) * k;
          lat = anim.from.lat + (anim.to.lat - anim.from.lat) * k;
          const ak = Math.min(1, elapsed / Math.min(anim.intervalMs, 650));
          angle = anim.from.angle + (anim.to.angle - anim.from.angle) * ak;
        } else {
          const extra = Math.min(550, elapsed - anim.intervalMs);
          const taper = extra * (1 - extra / 1100);
          lng = anim.to.lng + anim.velLng * taper;
          lat = anim.to.lat + anim.velLat * taper;
          angle = anim.to.angle;
        }

        // Projeta a posição animada na polilinha ativa e corta o traço em sincronia com a seta (~30 qps).
        const features = smoothedFeaturesRef.current;
        if (trackingRef.current && !meArrivedRef.current && features.length > 0) {
          const first = features[0];
          const cut = trimActiveLeg(first.geometry.coordinates, [lng, lat], progressAlongRef.current);
          progressAlongRef.current = cut.alongM;
          if (cut.snapped) {
            lng = cut.snapped[0];
            lat = cut.snapped[1];
            // Colado na rota, a seta aponta para onde a rota segue (não para a direção ruidosa do GPS ou
            // da bússola). O giro é suave e nunca passa de um meio-giro de uma vez só.
            const along = aheadBearing(cut.trimmed);
            if (along !== null) {
              const base = mePos.current?.angle ?? angle;
              const delta = ((((along - base) % 360) + 540) % 360) - 180;
              angle = base + delta * Math.min(1, frameDt / 140);
            }
          }
          if (frameNow - anim.lastLineAt >= 32 || elapsed >= anim.intervalMs) {
            anim.lastLineAt = frameNow;
            (mapInst.getSource("legs") as GeoJSONSource | undefined)?.setData({
              type: "FeatureCollection",
              features: [
                { ...first, geometry: { ...first.geometry, coordinates: cut.trimmed } },
                ...features.slice(1),
              ],
            });
          }
        }

        mePos.current = { lng, lat, angle };
        marker.setLngLat([lng, lat]).setRotation(meArrivedRef.current ? mapInst.getBearing() : angle);

        if (
          followRef.current &&
          drivingRef.current &&
          !meArrivedRef.current &&
          !offCenterRef.current &&
          frameNow >= anim.zoomUntil
        ) {
          const curBearing = mapInst.getBearing();
          const wantBearing = headingUpRef.current && anim.hasHeading ? (((angle % 360) + 360) % 360) : 0;
          const bDelta = ((((wantBearing - curBearing) % 360) + 540) % 360) - 180;
          const nextBearing = Math.abs(bDelta) < 0.05 ? wantBearing : curBearing + bDelta * Math.min(1, frameDt / 180);
          const curPitch = mapInst.getPitch();
          const nextPitch = Math.abs(NAV_PITCH - curPitch) < 0.1 ? NAV_PITCH : curPitch + (NAV_PITCH - curPitch) * Math.min(1, frameDt / 220);
          mapInst.jumpTo({
            center: [lng, lat],
            zoom: zoomTarget.current ?? mapInst.getZoom(),
            pitch: nextPitch,
            bearing: nextBearing,
            padding: navPadding,
          });
        }

        const settled = anim.intervalMs <= 0 || (meArrivedRef.current && elapsed >= anim.intervalMs);
        if (settled) {
          meFrame.current = 0;
        } else {
          meFrame.current = requestAnimationFrame(loop);
        }
      };
      meFrame.current = requestAnimationFrame(loop);
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [meLat, meLng, meHeading, meSpeed, meArrived, follow, driving, headingUp]);

  // Transição suave para a câmera 3D de navegação (ao iniciar viagem, retomar movimento ou tocar em Centralizar).
  useEffect(() => {
    const m = map.current;
    if (!m || !follow || !driving || meArrived || offCenterRef.current || meLat === undefined || meLng === undefined) return;
    followed.current = true;
    zoomTarget.current = navZoom;
    const pos = mePos.current ?? { lng: meLng, lat: meLat, angle: meHeading ?? 0 };
    const duration = reduceMotion() ? 0 : 1650;
    if (meAnim.current) meAnim.current.zoomUntil = performance.now() + duration;
    m.easeTo({
      center: [pos.lng, pos.lat],
      zoom: navZoom,
      pitch: NAV_PITCH,
      padding: navPadding,
      bearing: headingUp ? (meHeading ?? pos.angle) : 0,
      duration,
      easing: (t) => (t < 0.5 ? 4 * t * t * t : 1 - Math.pow(-2 * t + 2, 3) / 2),
    });
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [follow, driving, meArrived, zoomKey, meLat === undefined, navZoom, recenterNonce]);

  // Ligar ou desligar a bússola gira suavemente na hora.
  useEffect(() => {
    const m = map.current;
    if (!m || !follow || offCenterRef.current || !driving || meArrived) return;
    const angle = mePos.current?.angle ?? meHeading ?? 0;
    const duration = reduceMotion() ? 0 : 800;
    if (meAnim.current) meAnim.current.zoomUntil = performance.now() + duration;
    m.easeTo({ bearing: headingUp ? angle : 0, duration });
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [headingUp]);

  // Visão geral 2D suave do que falta (sem inclinação, norte para cima) quando o veículo para por alguns segundos ou chega numa parada.
  const overviewKey = overview ? overview.length + ":" + overview[0]?.join(",") + ":" + overview[overview.length - 1]?.join(",") : "";
  useEffect(() => {
    const m = map.current;
    if (!m || !me || offCenterRef.current || (follow && driving && !meArrived)) return;
    const bounds = new LngLatBounds();
    const cur = mePos.current ?? { lng: me.lng, lat: me.lat };
    bounds.extend([cur.lng, cur.lat]);
    if (overview && overview.length >= 2) {
      overview.forEach((c) => bounds.extend(c));
    } else {
      latest.current.points.forEach((p) => bounds.extend([p.lng, p.lat]));
    }
    if (bounds.isEmpty()) return;
    const duration = reduceMotion() ? 0 : 1750;
    if (meAnim.current) meAnim.current.zoomUntil = performance.now() + duration;
    try {
      const cam = m.cameraForBounds(bounds, { padding: latest.current.padding, maxZoom: 16 });
      if (cam?.center && cam.zoom !== undefined) {
        m.easeTo({
          center: cam.center,
          zoom: cam.zoom,
          pitch: 0,
          bearing: 0,
          padding: { top: 0, right: 0, bottom: 0, left: 0 },
          duration,
          easing: (t) => 1 - Math.pow(1 - t, 3),
        });
        return;
      }
    } catch {
      // fallback para fitBounds direto
    }
    m.fitBounds(bounds, {
      padding: latest.current.padding,
      pitch: 0,
      bearing: 0,
      duration,
      maxZoom: 16,
    });
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [follow, driving, meArrived, overviewKey, me === null, recenterNonce]);

  // Ao tocar em "Centralizar", libera o bloqueio manual e reaproxima suavemente.
  const handleRecenter = () => {
    setOffCenter(false);
    const m = map.current;
    if (!m || meLat === undefined || meLng === undefined) return;
    const pos = mePos.current ?? { lng: meLng, lat: meLat, angle: meHeading ?? 0 };
    if (driving && !meArrived) {
      zoomTarget.current = navZoom;
      const duration = reduceMotion() ? 0 : 950;
      if (meAnim.current) meAnim.current.zoomUntil = performance.now() + duration;
      m.easeTo({
        center: [pos.lng, pos.lat],
        zoom: navZoom,
        pitch: NAV_PITCH,
        padding: navPadding,
        bearing: headingUp ? (meHeading ?? pos.angle) : 0,
        duration,
      });
    } else {
      const bounds = new LngLatBounds();
      bounds.extend([pos.lng, pos.lat]);
      overview?.forEach((c) => bounds.extend(c));
      if (!bounds.isEmpty()) {
        m.fitBounds(bounds, { padding: latest.current.padding, pitch: 0, bearing: 0, duration: reduceMotion() ? 0 : 950, maxZoom: 16 });
      }
    }
  };

  const popupLat = popupAt?.lat;
  const popupLng = popupAt?.lng;
  useEffect(() => {
    const m = map.current;
    if (!m || popupLat === undefined || popupLng === undefined) return;
    let closedByUs = false;
    const popup = new Popup({ offset: 18, maxWidth: "min(320px, calc(100vw - 32px))", focusAfterOpen: false })
      .setLngLat([popupLng, popupLat])
      .setDOMContent(popupEl)
      .addTo(m);
    popup.on("close", () => {
      if (!closedByUs) latest.current.onPopupClose();
    });
    return () => {
      closedByUs = true;
      popup.remove();
    };
  }, [popupLat, popupLng, popupEl]);

  useEffect(() => {
    const m = map.current;
    if (!m || !fitKey || tracking) return;
    const { points, legs, padding } = latest.current;
    const bounds = new LngLatBounds();
    points.forEach((p) => bounds.extend([p.lng, p.lat]));
    legs?.forEach((leg) => leg.coordinates.forEach((c) => bounds.extend(c)));
    if (bounds.isEmpty()) return;
    const duration = reduceMotion() ? 0 : 1600;
    if (points.length === 1) {
      m.flyTo({ center: [points[0].lng, points[0].lat], zoom: 13, padding, duration });
    } else {
      m.fitBounds(bounds, { padding, duration, maxZoom: 15 });
    }
  }, [fitKey, tracking]);

  return (
    <div className="absolute inset-0">
      <div ref={container} className="size-full" />
      {popupAt && createPortal(children, popupEl)}
      {me && !compassHidden && (
        <div className="pointer-events-none absolute left-4 top-16 z-10 flex items-center gap-2">
          <button
            type="button"
            onClick={onToggleHeadingUp}
            aria-pressed={headingUp}
            aria-label={compassLabel}
            title={compassLabel}
            className="glass pointer-events-auto grid size-10 place-items-center rounded-[var(--radius)] border border-line text-ink-2 shadow-panel hover:text-accent"
          >
            <svg
              aria-hidden="true"
              viewBox="0 0 20 20"
              className="size-5"
              fill="none"
              stroke="currentColor"
              strokeWidth="1.7"
              strokeLinecap="round"
              strokeLinejoin="round"
              style={{ transform: headingUp ? "rotate(0deg)" : "rotate(45deg)", transition: "transform .3s" }}
            >
              <path d="M10 2.5l3.5 8h-7z" fill={headingUp ? "currentColor" : "none"} />
              <path d="M10 17.5l-3.5-7h7z" />
            </svg>
          </button>
          {offCenter && (
            <button
              type="button"
              onClick={handleRecenter}
              aria-label={recenterLabel}
              title={recenterLabel}
              className="glass pointer-events-auto grid size-10 place-items-center rounded-[var(--radius)] border border-line text-accent shadow-panel hover:bg-hover"
            >
              <svg
                aria-hidden="true"
                viewBox="0 0 20 20"
                className="size-4"
                fill="none"
                stroke="currentColor"
                strokeWidth="1.7"
                strokeLinecap="round"
                strokeLinejoin="round"
              >
                <circle cx="10" cy="10" r="2.8" fill="currentColor" stroke="none" />
                <circle cx="10" cy="10" r="6.2" />
                <path d="M10 1.8v2.2M10 16v2.2M1.8 10H4M16 10h2.2" />
              </svg>
            </button>
          )}
        </div>
      )}
    </div>
  );
}
