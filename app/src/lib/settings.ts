/** Preferências da pessoa, guardadas no aparelho (localStorage). Mesmo formato do site. */
import { isLanguageChoice, type LanguageChoice } from "../i18n/locale";

export type ThemeChoice = "system" | "light" | "dark";
export type FontSize = "sm" | "md" | "lg" | "xl";

export const BLOCK_IDS = ["rotas", "inicio", "paradas", "acoes", "resumo"] as const;
export type BlockId = (typeof BLOCK_IDS)[number];

/** Margem dos blocos até a borda da tela (px). */
export const EDGE_MARGIN = 16;

/**
 * Bloco solto sobre o mapa: distância (px) até a borda horizontal e a vertical
 * mais próximas. Guardar a borda de referência mantém o bloco no canto certo
 * quando a janela muda de tamanho.
 */
export interface FreePosition {
  h: "left" | "right";
  x: number;
  v: "top" | "bottom";
  y: number;
}

/**
 * Posição dos blocos. Perto da borda esquerda ou direita o bloco gruda numa
 * coluna (empilhado com os outros); fora disso fica solto.
 */
export interface BlockLayout {
  left: BlockId[];
  right: BlockId[];
  free: Partial<Record<BlockId, FreePosition>>;
}

export const DEFAULT_LAYOUT: BlockLayout = {
  // Canto superior esquerdo: as últimas rotas salvas.
  left: ["rotas"],
  right: ["inicio", "paradas", "acoes"],
  free: { resumo: { h: "left", x: EDGE_MARGIN, v: "bottom", y: EDGE_MARGIN } },
};

/** Notificações da viagem (Android). Desligadas até a pessoa aceitar a pergunta do primeiro uso. */
export interface NotifySettings {
  enabled: boolean;
  /** O card fixo com a próxima parada, a chegada, o tempo e a distância. */
  card: boolean;
  /** Avisos em destaque: mudança de rota, chegada e próxima parada. */
  alerts: boolean;
  /** A pergunta do primeiro uso já foi feita. */
  asked: boolean;
}

export const DEFAULT_NOTIFY: NotifySettings = { enabled: false, card: true, alerts: true, asked: false };

/** Atualização pelo GitHub: procura sozinho ao abrir (padrão ligado). */
export interface UpdateSettings {
  auto: boolean;
}

/** Tela durante o modo viagem: impedir hibernação/apagar e brilho alto (padrão ligados). */
export interface TripScreenSettings {
  keepAwake: boolean;
  highBrightness: boolean;
  /** Brilho da tela durante a viagem, em porcentagem (vale com `highBrightness` ligado). */
  brightness: number;
}

/** Faixa do controle de brilho. 80% lê bem ao sol sem esquentar tanto quanto o máximo. */
export const BRIGHTNESS_MIN = 20;
export const DEFAULT_BRIGHTNESS = 80;

const brightnessOf = (value: unknown): number =>
  typeof value === "number" && Number.isFinite(value)
    ? Math.min(100, Math.max(BRIGHTNESS_MIN, Math.round(value)))
    : DEFAULT_BRIGHTNESS;

export const DEFAULT_TRIP_SCREEN: TripScreenSettings = {
  keepAwake: true,
  highBrightness: true,
  brightness: DEFAULT_BRIGHTNESS,
};

/** Local favorito (saída ou chegada padrão). */
export interface SavedPlace {
  lat: number;
  lng: number;
  label: string;
}

/** Opções da janela de chegada avisada ao cliente (minutos para mais e para menos; 0 = não mostrar). */
export const ARRIVAL_WINDOW_OPTIONS = [0, 5, 10, 15, 20, 30];

export interface Settings {
  theme: ThemeChoice;
  /** Idioma da interface; "system" segue o aparelho. */
  language: LanguageChoice;
  fontSize: FontSize;
  /** Permanência que cada nova parada recebe (minutos). */
  defaultDwellMinutes: number;
  layout: BlockLayout;
  notifications: NotifySettings;
  tripScreen: TripScreenSettings;
  updates: UpdateSettings;
  /** A pessoa leu e aceitou como as rotas salvas são guardadas (só neste computador). */
  libraryConsent: boolean;
  /** Minutos para mais e para menos na previsão avisada ao cliente (0 = não mostrar). */
  arrivalWindowMinutes: number;
  /** Saída e chegada preenchidas sozinhas numa rota nova (continuam editáveis). */
  defaultStart: SavedPlace | null;
  defaultEnd: SavedPlace | null;
}

export const SETTINGS_KEY = "rotas:config";
/** Chave antiga, de quando só o idioma era guardado. */
const OLD_LANGUAGE_KEY = "rotas:lang";
const MAX_DWELL_MINUTES = 720;

/**
 * O app abre em português do Brasil, o idioma principal: o Windows pode estar
 * em inglês mesmo para quem escreve em português. "Sistema" fica à escolha.
 */
export const DEFAULT_SETTINGS: Settings = {
  theme: "system",
  language: "pt-BR",
  fontSize: "sm",
  defaultDwellMinutes: 0,
  layout: DEFAULT_LAYOUT,
  notifications: DEFAULT_NOTIFY,
  tripScreen: DEFAULT_TRIP_SCREEN,
  updates: { auto: true },
  libraryConsent: false,
  arrivalWindowMinutes: 10,
  defaultStart: null,
  defaultEnd: null,
};

/** Tamanho base da fonte (px). Tudo usa rem, então a interface escala junto. */
export const FONT_PX: Record<FontSize, number> = { sm: 14, md: 16, lg: 18, xl: 20 };

const oneOf = <T extends string>(value: unknown, options: readonly T[], fallback: T): T =>
  options.includes(value as T) ? (value as T) : fallback;

const isBlock = (value: unknown): value is BlockId => BLOCK_IDS.includes(value as BlockId);

function normalizePosition(value: unknown): FreePosition | null {
  const p = value as Partial<FreePosition> | null;
  if (!p || typeof p !== "object") return null;
  if (p.h !== "left" && p.h !== "right") return null;
  if (p.v !== "top" && p.v !== "bottom") return null;
  if (!Number.isFinite(p.x) || !Number.isFinite(p.y)) return null;
  return { h: p.h, v: p.v, x: Math.max(0, Math.round(p.x!)), y: Math.max(0, Math.round(p.y!)) };
}

/** Cada bloco aparece uma vez só: numa coluna ou solto. Os que faltarem voltam ao lugar padrão. */
export function normalizeLayout(value: unknown): BlockLayout {
  const raw = (value && typeof value === "object" ? value : {}) as Partial<Record<keyof BlockLayout, unknown>>;
  const seen = new Set<BlockId>();
  const column = (list: unknown): BlockId[] => {
    const out: BlockId[] = [];
    if (!Array.isArray(list)) return out;
    for (const id of list) {
      if (isBlock(id) && !seen.has(id)) {
        seen.add(id);
        out.push(id);
      }
    }
    return out;
  };
  const layout: BlockLayout = { left: column(raw.left), right: column(raw.right), free: {} };

  const free = (raw.free && typeof raw.free === "object" ? raw.free : {}) as Record<string, unknown>;
  for (const id of BLOCK_IDS) {
    if (seen.has(id)) continue;
    const position = normalizePosition(free[id]);
    if (position) {
      layout.free[id] = position;
      seen.add(id);
    }
  }

  for (const id of BLOCK_IDS) {
    if (seen.has(id)) continue;
    const position = DEFAULT_LAYOUT.free[id];
    if (position) layout.free[id] = { ...position };
    else if (DEFAULT_LAYOUT.left.includes(id)) layout.left.push(id);
    else layout.right.push(id);
  }
  return layout;
}

function normalizeNotify(value: unknown): NotifySettings {
  const raw = (value && typeof value === "object" ? value : {}) as Partial<Record<keyof NotifySettings, unknown>>;
  return {
    // Só liga com um "sim" explícito; o resto fica desligado.
    enabled: raw.enabled === true,
    card: raw.card !== false,
    alerts: raw.alerts !== false,
    asked: raw.asked === true,
  };
}

function normalizePlace(value: unknown): SavedPlace | null {
  const p = value as Partial<SavedPlace> | null;
  if (!p || typeof p !== "object" || typeof p.label !== "string") return null;
  const { lat, lng } = p;
  if (typeof lat !== "number" || typeof lng !== "number" || !(Math.abs(lat) <= 90) || !(Math.abs(lng) <= 180)) return null;
  return { lat, lng, label: p.label.slice(0, 200) };
}

/** Aceita qualquer coisa vinda do armazenamento e devolve preferências válidas. */
export function normalizeSettings(value: unknown): Settings {
  const raw = (value && typeof value === "object" ? value : {}) as Partial<Record<keyof Settings, unknown>>;
  const dwell = Number(raw.defaultDwellMinutes);
  return {
    theme: oneOf(raw.theme, ["system", "light", "dark"] as const, DEFAULT_SETTINGS.theme),
    language: isLanguageChoice(raw.language) ? raw.language : DEFAULT_SETTINGS.language,
    fontSize: oneOf(raw.fontSize, ["sm", "md", "lg", "xl"] as const, DEFAULT_SETTINGS.fontSize),
    defaultDwellMinutes: Number.isFinite(dwell) && dwell > 0 ? Math.min(Math.round(dwell), MAX_DWELL_MINUTES) : 0,
    layout: normalizeLayout(raw.layout),
    notifications: normalizeNotify(raw.notifications),
    tripScreen: {
      keepAwake: (raw.tripScreen as Partial<TripScreenSettings> | undefined)?.keepAwake !== false,
      highBrightness: (raw.tripScreen as Partial<TripScreenSettings> | undefined)?.highBrightness !== false,
      brightness: brightnessOf((raw.tripScreen as Partial<TripScreenSettings> | undefined)?.brightness),
    },
    // Só desliga com um "não" explícito.
    updates: { auto: (raw.updates as Partial<UpdateSettings> | undefined)?.auto !== false },
    libraryConsent: raw.libraryConsent === true,
    arrivalWindowMinutes: ARRIVAL_WINDOW_OPTIONS.includes(raw.arrivalWindowMinutes as number)
      ? (raw.arrivalWindowMinutes as number)
      : DEFAULT_SETTINGS.arrivalWindowMinutes,
    defaultStart: normalizePlace(raw.defaultStart),
    defaultEnd: normalizePlace(raw.defaultEnd),
  };
}

export function loadSettings(): Settings {
  try {
    const text = localStorage.getItem(SETTINGS_KEY);
    if (text) return normalizeSettings(JSON.parse(text));
    const old = localStorage.getItem(OLD_LANGUAGE_KEY);
    if (old) return normalizeSettings({ language: old });
  } catch {
    // armazenamento indisponível ou corrompido: vale o padrão
  }
  return normalizeSettings({});
}

export function saveSettings(settings: Settings): void {
  try {
    localStorage.setItem(SETTINGS_KEY, JSON.stringify(settings));
  } catch {
    // sem espaço ou bloqueado: a escolha vale só nesta sessão
  }
}
