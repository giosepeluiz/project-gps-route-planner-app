/**
 * Tamanho da interface proporcional à resolução da tela.
 *
 * Tudo usa rem, então basta mudar o tamanho da fonte da raiz. A base vem do
 * "Tamanho do texto" das Configurações (14 px por padrão). Em telas grandes
 * (4K) a interface encolhe sozinha: até 1440 px de altura real fica em 100%;
 * acima disso diminui na proporção, com piso de 80%. Ctrl + e Ctrl - ajustam
 * por cima disso, e Ctrl 0 volta ao automático.
 *
 * No celular a conta é outra: a tela tem muitos pixels reais, mas é pequena e
 * lida de longe (no carro). Lá o texto nunca encolhe e cresce 20%, como nos
 * aplicativos de navegação.
 */
import { FONT_PX, type FontSize } from "./settings";

const KEY = "rotas:ui-scale";
const STEP = 0.1;
const MIN = 0.6;
const MAX = 1.6;

let fontSize: FontSize = "sm";

/** Fator automático: 1 até 1440 px reais de altura, menor acima disso. */
export function autoScale(physicalHeight: number): number {
  if (!Number.isFinite(physicalHeight) || physicalHeight <= 1440) return 1;
  return Math.max(0.8, 1440 / physicalHeight);
}

function userScale(): number {
  const raw = Number(localStorage.getItem(KEY));
  return Number.isFinite(raw) && raw >= MIN && raw <= MAX ? raw : 1;
}

/** Aumento do texto no celular (aparelho de toque ou janela estreita). */
export const PHONE_SCALE = 1.2;

/** Celular: toque como ponteiro principal ou janela estreita. */
export function isPhone(): boolean {
  return window.matchMedia("(pointer: coarse)").matches || window.innerWidth < 768;
}

function apply(): void {
  const physicalHeight = window.screen.height * window.devicePixelRatio;
  const base = isPhone() ? PHONE_SCALE : autoScale(physicalHeight);
  const px = FONT_PX[fontSize] * base * userScale();
  document.documentElement.style.fontSize = `${px.toFixed(2)}px`;
}

function adjust(next: number): void {
  const value = Math.min(MAX, Math.max(MIN, Math.round(next * 100) / 100));
  if (value === 1) localStorage.removeItem(KEY);
  else localStorage.setItem(KEY, String(value));
  apply();
}

/** Muda o tamanho do texto escolhido nas Configurações. */
export function setFontSize(size: FontSize): void {
  fontSize = size;
  apply();
}

/** Liga o ajuste por resolução e os atalhos Ctrl + / Ctrl - / Ctrl 0. */
export function initUiScale(size: FontSize): void {
  fontSize = size;
  apply();
  window.addEventListener("resize", apply);
  window.addEventListener("keydown", (e) => {
    if (!e.ctrlKey || e.altKey) return;
    if (e.key === "+" || e.key === "=") adjust(userScale() + STEP);
    else if (e.key === "-" || e.key === "_") adjust(userScale() - STEP);
    else if (e.key === "0") adjust(1);
    else return;
    e.preventDefault();
  });
}
