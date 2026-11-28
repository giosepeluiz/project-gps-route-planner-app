import { useEffect, useState } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import type { ReactNode } from "react";

/**
 * Barra de título integrada (Windows): ícone e nome à esquerda, os três
 * botões do sistema à direita, com as medidas e os glifos do Windows 11.
 * O resto da tela é o do site; a barra só substitui a do sistema.
 * Fase 3: botões nativos para ter o menu de Snap Layouts (docs/DESIGN.md, seção 3).
 */
/** Botão da barra: só o ícone (o texto vai na dica e no nome acessível). */
export interface ToolbarAction {
  id: string;
  label: string;
  icon: ReactNode;
  onSelect: () => void;
}

export function TitleBar({
  title,
  actions,
  onClose,
}: {
  title: string;
  actions: ToolbarAction[];
  /** Fechar a janela (a tela pergunta antes se há rota sem salvar). */
  onClose: () => void;
}) {
  const appWindow = getCurrentWindow();
  const [maximized, setMaximized] = useState(false);

  useEffect(() => {
    let unlisten: (() => void) | undefined;
    const sync = () => appWindow.isMaximized().then(setMaximized);
    sync();
    appWindow.onResized(sync).then((fn) => (unlisten = fn));
    const blur = () => document.documentElement.setAttribute("data-window-blurred", "");
    const focus = () => document.documentElement.removeAttribute("data-window-blurred");
    window.addEventListener("blur", blur);
    window.addEventListener("focus", focus);
    return () => {
      unlisten?.();
      window.removeEventListener("blur", blur);
      window.removeEventListener("focus", focus);
    };
  }, [appWindow]);

  return (
    <header
      className="titlebar glass relative z-20 flex h-[var(--titlebar-h)] shrink-0 items-center border-b border-line"
      data-tauri-drag-region
    >
      <img src="/app-icon.svg" alt="" className="pointer-events-none ml-3 size-4" />
      <span className="pointer-events-none ml-2.5 text-xs">{title}</span>

      <div className="ml-auto flex">
        {actions.map((action) => (
          <button
            key={action.id}
            id={action.id === "config" ? "botao-menu" : undefined}
            type="button"
            className="caption-button !font-sans"
            aria-label={action.label}
            title={action.label}
            onClick={action.onSelect}
          >
            <span className="grid size-[18px] place-items-center [&>svg]:size-[16px]">{action.icon}</span>
          </button>
        ))}
        <button type="button" className="caption-button" aria-label="Minimizar" onClick={() => appWindow.minimize()}>
          {"\uE921"}
        </button>
        <button
          type="button"
          className="caption-button"
          aria-label={maximized ? "Restaurar" : "Maximizar"}
          onClick={() => appWindow.toggleMaximize()}
        >
          {maximized ? "\uE923" : "\uE922"}
        </button>
        <button type="button" className="caption-button close" aria-label="Fechar" onClick={onClose}>
          {"\uE8BB"}
        </button>
      </div>
    </header>
  );
}
