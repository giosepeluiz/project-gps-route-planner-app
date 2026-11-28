/** Textos dos relatórios em PDF, nos quatro idiomas (do site, para o relatório ser o mesmo). */
import type { Locale } from "../i18n/locale";

export interface ReportLabels {
  app: string;
  depTitle: string;
  finalTitle: string;
  generated: string;
  version: string;
  author: string;
  route: string;
  roundTrip: string;
  noEnd: string;
  overview: string;
  map: string;
  stops: string;
  stopCount: string;
  n: string;
  place: string;
  arrive: string;
  dwell: string;
  leave: string;
  drive: string;
  distance: string;
  rest: string;
  departure: string;
  arrival: string;
  totalTime: string;
  driving: string;
  stopped: string;
  restBreaks: string;
  totalDistance: string;
  aiComment: string;
  aiNote: string;
  analysis: string;
  planned: string;
  actual: string;
  diff: string;
  comparison: string;
  charts: string;
  chartLegs: string;
  chartTime: string;
  moving: string;
  paused: string;
  avgSpeed: string;
  reroutes: string;
  stopsDone: string;
  legs: string;
  leg: string;
  start: string;
  end: string;
  backToStart: string;
  depIntro: (start: string, n: number, end: string, dep: string, arr: string, total: string, km: string) => string;
  depBreaks: (count: number, total: string) => string;
  finalIntro: (actual: string, planned: string | null, km: string, done: number, planned2: number) => string;
  finalSpeed: (avg: string, stopped: string) => string;
  printHint: string;
  verdict: Record<"good" | "fair" | "poor", string>;
  footer: (author: string, version: string, date: string) => string;
}

const ptBR: ReportLabels = {
  app: "Planejador de Rotas",
  depTitle: "Relatório de saída",
  finalTitle: "Relatório final da viagem",
  generated: "Gerado em",
  version: "Versão do app",
  author: "Criador do aplicativo",
  route: "Rota",
  roundTrip: "ida e volta",
  noEnd: "termina na última parada",
  overview: "Resumo",
  map: "Mapa da rota",
  stops: "Sequência de paradas",
  stopCount: "Paradas",
  n: "Nº",
  place: "Local",
  arrive: "Chegada",
  dwell: "Permanência",
  leave: "Saída",
  drive: "Direção",
  distance: "Distância",
  rest: "Pausa",
  departure: "Saída",
  arrival: "Chegada",
  totalTime: "Tempo total",
  driving: "Dirigindo",
  stopped: "Parado",
  restBreaks: "Pausas para descanso",
  totalDistance: "Distância total",
  aiComment: "Comentário sobre a ordem das paradas",
  aiNote: "Texto gerado por IA; pode conter imprecisões. A ordem das paradas vem sempre do algoritmo.",
  analysis: "Análise técnica",
  planned: "Previsto",
  actual: "Real",
  diff: "Diferença",
  comparison: "Previsto e real",
  charts: "Gráficos",
  chartLegs: "Tempo dirigindo por trecho (min)",
  chartTime: "Distribuição do tempo da viagem",
  moving: "Em movimento",
  paused: "Pausado",
  avgSpeed: "Velocidade média em movimento",
  reroutes: "Recálculos de rota",
  stopsDone: "Paradas concluídas",
  legs: "Trechos",
  leg: "Trecho",
  start: "Início",
  end: "Fim",
  backToStart: "Volta ao início",
  depIntro: (s, n, e, d, a, t, k) =>
    `A rota sai de ${s}, passa por ${n} parada(s) e ${e}. A saída está prevista para ${d} e a chegada para ${a}, num total de ${t}${k ? ` e cerca de ${k}` : ""}.`,
  depBreaks: (c, t) => `Estão planejadas ${c} pausa(s) para descanso, somando ${t}, já incluídas nos horários.`,
  finalIntro: (a, p, k, d, n) =>
    `A viagem levou ${a}${p ? `, contra ${p} previstos` : ""}, e percorreu ${k}. Foram concluídas ${d} de ${n} parada(s).`,
  finalSpeed: (v, s) => `A velocidade média em movimento foi de ${v}, e o tempo parado somou ${s}.`,
  printHint: "Para salvar em PDF, escolha \"Salvar como PDF\" na janela de impressão.",
  verdict: { good: "Dentro do previsto", fair: "Desvios moderados", poor: "Desvios grandes" },
  footer: (a, v, d) => `Planejador de Rotas ${v} · criado por ${a} · gerado em ${d}`,
};

const ptPT: ReportLabels = {
  ...ptBR,
  app: "Planeador de Rotas",
  depTitle: "Relatório de partida",
  generated: "Gerado a",
  version: "Versão da app",
  author: "Criador da aplicação",
  stopped: "Parado",
  printHint: "Para guardar em PDF, escolha \"Guardar como PDF\" na janela de impressão.",
  footer: (a, v, d) => `Planeador de Rotas ${v} · criado por ${a} · gerado a ${d}`,
};

const enGB: ReportLabels = {
  app: "Route Planner",
  depTitle: "Departure report",
  finalTitle: "Final trip report",
  generated: "Generated on",
  version: "App version",
  author: "App creator",
  route: "Route",
  roundTrip: "round trip",
  noEnd: "ends at the last stop",
  overview: "Summary",
  map: "Route map",
  stops: "Stop sequence",
  stopCount: "Stops",
  n: "No.",
  place: "Place",
  arrive: "Arrival",
  dwell: "Dwell",
  leave: "Departure",
  drive: "Driving",
  distance: "Distance",
  rest: "Break",
  departure: "Departure",
  arrival: "Arrival",
  totalTime: "Total time",
  driving: "Driving",
  stopped: "Stopped",
  restBreaks: "Rest breaks",
  totalDistance: "Total distance",
  aiComment: "Comment on the stop order",
  aiNote: "AI-generated text; it may contain inaccuracies. The stop order always comes from the algorithm.",
  analysis: "Technical analysis",
  planned: "Planned",
  actual: "Actual",
  diff: "Difference",
  comparison: "Planned and actual",
  charts: "Charts",
  chartLegs: "Driving time per leg (min)",
  chartTime: "How the trip time was spent",
  moving: "Moving",
  paused: "Paused",
  avgSpeed: "Average moving speed",
  reroutes: "Reroutes",
  stopsDone: "Stops completed",
  legs: "Legs",
  leg: "Leg",
  start: "Start",
  end: "End",
  backToStart: "Back to start",
  depIntro: (s, n, e, d, a, t, k) =>
    `The route leaves from ${s}, visits ${n} stop(s) and ${e}. Departure is planned for ${d} and arrival for ${a}, ${t} in total${k ? ` over about ${k}` : ""}.`,
  depBreaks: (c, t) => `${c} rest break(s) are planned, adding up to ${t}, already included in the times.`,
  finalIntro: (a, p, k, d, n) => `The trip took ${a}${p ? `, against ${p} planned` : ""}, covering ${k}. ${d} of ${n} stop(s) were completed.`,
  finalSpeed: (v, s) => `Average moving speed was ${v}, and time stopped added up to ${s}.`,
  printHint: "To save as PDF, choose \"Save as PDF\" in the print dialog.",
  verdict: { good: "On plan", fair: "Moderate deviations", poor: "Large deviations" },
  footer: (a, v, d) => `Route Planner ${v} · created by ${a} · generated on ${d}`,
};

const esES: ReportLabels = {
  app: "Planificador de Rutas",
  depTitle: "Informe de salida",
  finalTitle: "Informe final del viaje",
  generated: "Generado el",
  version: "Versión de la app",
  author: "Creador de la aplicación",
  route: "Ruta",
  roundTrip: "ida y vuelta",
  noEnd: "termina en la última parada",
  overview: "Resumen",
  map: "Mapa de la ruta",
  stops: "Secuencia de paradas",
  stopCount: "Paradas",
  n: "N.º",
  place: "Lugar",
  arrive: "Llegada",
  dwell: "Estancia",
  leave: "Salida",
  drive: "Conducción",
  distance: "Distancia",
  rest: "Pausa",
  departure: "Salida",
  arrival: "Llegada",
  totalTime: "Tiempo total",
  driving: "Conduciendo",
  stopped: "Parado",
  restBreaks: "Pausas de descanso",
  totalDistance: "Distancia total",
  aiComment: "Comentario sobre el orden de las paradas",
  aiNote: "Texto generado por IA; puede contener imprecisiones. El orden de las paradas siempre viene del algoritmo.",
  analysis: "Análisis técnico",
  planned: "Previsto",
  actual: "Real",
  diff: "Diferencia",
  comparison: "Previsto y real",
  charts: "Gráficos",
  chartLegs: "Tiempo de conducción por tramo (min)",
  chartTime: "Reparto del tiempo del viaje",
  moving: "En movimiento",
  paused: "En pausa",
  avgSpeed: "Velocidad media en movimiento",
  reroutes: "Recálculos de ruta",
  stopsDone: "Paradas completadas",
  legs: "Tramos",
  leg: "Tramo",
  start: "Inicio",
  end: "Fin",
  backToStart: "Vuelta al inicio",
  depIntro: (s, n, e, d, a, t, k) =>
    `La ruta sale de ${s}, pasa por ${n} parada(s) y ${e}. La salida está prevista a las ${d} y la llegada a las ${a}, con un total de ${t}${k ? ` y unos ${k}` : ""}.`,
  depBreaks: (c, t) => `Hay ${c} pausa(s) de descanso planificadas, que suman ${t}, ya incluidas en los horarios.`,
  finalIntro: (a, p, k, d, n) => `El viaje duró ${a}${p ? `, frente a ${p} previstos` : ""}, y recorrió ${k}. Se completaron ${d} de ${n} parada(s).`,
  finalSpeed: (v, s) => `La velocidad media en movimiento fue de ${v} y el tiempo parado sumó ${s}.`,
  printHint: "Para guardarlo en PDF, elige \"Guardar como PDF\" en la ventana de impresión.",
  verdict: { good: "Según lo previsto", fair: "Desvíos moderados", poor: "Desvíos grandes" },
  footer: (a, v, d) => `Planificador de Rutas ${v} · creado por ${a} · generado el ${d}`,
};

export const REPORT_LABELS: Record<Locale, ReportLabels> = { "pt-BR": ptBR, "pt-PT": ptPT, "en-GB": enGB, "es-ES": esES };
