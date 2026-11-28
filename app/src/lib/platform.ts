import { isTauri } from "@tauri-apps/api/core";

/** Em que sistema o app está. Fora do Tauri (Vite no navegador), "web". */
export type Platform = "windows" | "linux" | "android" | "macos" | "web";

export function currentPlatform(): Platform {
  if (!isTauri()) return "web";
  const ua = navigator.userAgent;
  if (/Android/i.test(ua)) return "android";
  if (/Windows/i.test(ua)) return "windows";
  if (/Mac OS X/i.test(ua)) return "macos";
  return "linux";
}

/** A barra de título é desenhada pelo app (Windows; no Linux, opcional depois). */
export const hasCustomTitleBar = (p: Platform) => p === "windows";
