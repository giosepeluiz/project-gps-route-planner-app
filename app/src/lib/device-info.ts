/**
 * Dados técnicos do aparelho para as estatísticas anônimas: modelo (quando o navegador
 * informa), sistema, navegador e tela. Nada que identifique a pessoa. Mesmo formato do site.
 */

/** Deixa só os caracteres que o servidor aceita (sem <, >, aspas, & nem quebras de linha). */
export const cleanTech = (text: string | undefined | null): string =>
  (text ?? "").replace(/[^\p{L}\p{N} ._\-()+,/;:]/gu, "").trim().slice(0, 60);

interface UAData {
  brands?: { brand: string; version: string }[];
  platform?: string;
  getHighEntropyValues?: (hints: string[]) => Promise<{ model?: string; platformVersion?: string }>;
}

function browserOf(ua: string, data: UAData | undefined): string {
  const brand = data?.brands?.find((b) => !/not.?a.?brand|chromium/i.test(b.brand));
  if (brand) return `${brand.brand} ${brand.version}`;
  const m = /(Edg|OPR|SamsungBrowser|Firefox|FxiOS|CriOS|Chrome|Version)\/(\d+)/.exec(ua);
  return m ? `${m[1] === "Version" ? "Safari" : m[1]} ${m[2]}` : "";
}

function platformOf(ua: string, data: UAData | undefined, version: string | undefined): string {
  const android = /Android ([\d.]+)/.exec(ua);
  if (android) return `Android ${android[1]}`;
  const ios = /OS (\d+[_\d]*) like Mac OS X/.exec(ua);
  if (ios) return `iOS ${ios[1].replace(/_/g, ".")}`;
  if (/Windows/.test(ua)) return `Windows ${version ?? ""}`.trim();
  if (/Linux/.test(ua)) return "Linux";
  return [data?.platform, version].filter(Boolean).join(" ");
}

function modelOf(ua: string, hinted: string | undefined): string {
  if (hinted) return hinted;
  const m = /Android [\d.]+; ([^;)]+)/.exec(ua);
  if (m && !/^K$/.test(m[1])) return m[1];
  return "";
}

export interface DeviceInfo {
  model: string;
  platform: string;
  browser: string;
  screen: string;
  viewport: string;
  pixelRatio: number;
  touch: boolean;
  orientation: "portrait" | "landscape" | "unknown";
  standalone: boolean;
  theme: "light" | "dark";
  fontSize: "sm" | "md" | "lg" | "xl";
}

export async function collectDevice(theme: "light" | "dark", fontSize: DeviceInfo["fontSize"]): Promise<DeviceInfo> {
  const ua = navigator.userAgent;
  const data = (navigator as Navigator & { userAgentData?: UAData }).userAgentData;
  let hints: { model?: string; platformVersion?: string } = {};
  try {
    hints = (await data?.getHighEntropyValues?.(["model", "platformVersion"])) ?? {};
  } catch {
    // sem Client Hints: fica com o User-Agent
  }
  const orientation = screen.orientation?.type ?? "";
  return {
    model: cleanTech(modelOf(ua, hints.model)),
    platform: cleanTech(platformOf(ua, data, hints.platformVersion)),
    browser: cleanTech(browserOf(ua, data)),
    screen: `${Math.round(screen.width)}x${Math.round(screen.height)}`,
    viewport: `${Math.round(window.innerWidth)}x${Math.round(window.innerHeight)}`,
    pixelRatio: Math.min(10, Math.max(0.5, Math.round(window.devicePixelRatio * 100) / 100)),
    touch: navigator.maxTouchPoints > 0,
    orientation: orientation.startsWith("portrait") ? "portrait" : orientation.startsWith("landscape") ? "landscape" : "unknown",
    standalone: window.matchMedia("(display-mode: standalone)").matches,
    theme,
    fontSize,
  };
}
