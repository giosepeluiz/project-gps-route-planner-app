import { useEffect, useState } from "react";

/**
 * Telas estreitas (celular em pé) ou baixas de aparelho de toque (celular deitado): os blocos
 * viram uma gaveta embaixo, em vez de cartões sobre o mapa.
 */
const QUERY = "(max-width: 767px), (pointer: coarse) and (max-height: 520px)";

export function useCompact(): boolean {
  const [compact, setCompact] = useState(() => window.matchMedia(QUERY).matches);
  useEffect(() => {
    const media = window.matchMedia(QUERY);
    const update = () => setCompact(media.matches);
    update();
    media.addEventListener("change", update);
    return () => media.removeEventListener("change", update);
  }, []);
  return compact;
}
