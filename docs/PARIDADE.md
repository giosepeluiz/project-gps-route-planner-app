# Paridade com o site (0.8.2)

Tudo o que o site faz e onde mora no app. Marque `[x]` quando estiver pronto
**nos três sistemas** (ou no sistema indicado). Origem: o código do site em
`Web/project-gps-route-planner/src`.

`[~]` = começado, ainda não pronto. Os itens do motor marcados `[x]` passam em `cargo test -p rotas-core`.

Legenda do destino: **M** = motor Rust (`crates/rotas-core`), **C** = casca
Tauri (`app/src-tauri`), **I** = interface (`app/src`), **S** = site (ponte `/api/v1`).

## Planejamento

| Feito | Recurso | Origem no site | Destino |
|---|---|---|---|
| [x] | Ordem exata até 10 paradas (Held-Karp), heurística de 11 a 20 (vizinho mais próximo + 2-opt + Or-opt) | `lib/solver.ts` | M `solver.rs` |
| [x] | Travas por posição, o resto otimizado em volta | `lib/solver.ts`, `lib/locks.ts` | M `solver.rs` |
| [x] | "Chegar até" com iteração por faixa de 15 min (máx. 3) | `lib/solver.ts` (`planArrival`) | M `solver.rs` |
| [x] | Chegar até numa parada específica | `lib/server/plan.ts` | M `plan.rs` |
| [~] | Tempo de permanência por parada (5 min a 2 h, "Outro…", máx. 12 h) | `lib/plan.ts`, `components/DwellPicker.tsx` | M + I |
| [~] | Pausas para descanso (sem local, travadas num trecho, duas não juntas) | `lib/breaks.ts`, `components/BreakDialog.tsx` | M + I |
| [x] | Paradas concluídas (riscadas, trecho cinza) | `components/StopList.tsx` | I |
| [x] | Ida e volta / fim diferente / termina na última parada | `components/RoutePlanner.tsx` | I |
| [~] | Limite de 20 paradas e aviso de ordem aproximada a partir de 11 | `lib/stops.ts` | M + I |
| [x] | Economia em relação à ordem digitada; quanto levaria sem as travas | `lib/server/plan.ts` | M |
| [x] | Distância total | `lib/server/route-geometry.ts` | M |

## Tempos e traçado

| Feito | Recurso | Origem | Destino |
|---|---|---|---|
| [~] | Matriz TomTom v2 com trânsito ao vivo (próxima hora) ou histórico | `lib/server/matrix.ts` | S + M |
| [~] | Reserva OpenRouteService; estimativa por distância (× 1.4 a 35 km/h) | `lib/server/matrix.ts` | S + M |
| [x] | Cache por par de locais e faixa de 15 min | `lib/server/cache.ts` | M (SQLite) |
| [x] | Tempo limite 8 s, nova tentativa, *circuit breaker* (3 falhas → 60 s) | `lib/server/resilience.ts` | M |
| [~] | Traçado pelas ruas sem balsa (recusa a rota que vier com balsa) | `lib/server/route-geometry.ts` | S + M |
| [~] | "Sem rota" ao vivo conferido com o trânsito histórico | `lib/server/route-geometry.ts` | M |
| [~] | Rota nova saindo no sentido do carro (`vehicleHeading`) | `lib/server/route-geometry.ts` | M |

## Locais e busca

| Feito | Recurso | Origem | Destino |
|---|---|---|---|
| [x] | Coordenadas: decimal, DMS, DDM, vírgula ou ponto, hemisférios N/S/E/W/L/O | `lib/coordinates.ts` | M `coords.rs` |
| [x] | Links de 10 apps de mapas + `geo:` + geohash do Waze | `lib/map-urls.ts` | M `map_urls.rs` |
| [x] | Links curtos só numa lista fixa de domínios, conferindo cada redirecionamento | `lib/server/resolve.ts` | M |
| [~] | Nominatim (1/s) com TomTom de reserva, cache de 30 dias | `lib/server/geocode.ts` | M |
| [~] | Sugestões enquanto digita (TomTom, 3 letras, pausa, cache de 1 dia) | `lib/server/suggest.ts`, `components/PlaceField.tsx` | S + M + I |
| [~] | Nome da zona (bairro/freguesia) para coordenadas | `lib/server/geocode.ts` | M |
| [x] | Clique no mapa: endereço + adicionar / usar como início / fim | `components/PlacePopup.tsx` | I |
| [x] | Botão direito / toque longo: parada ali, com Desfazer | `components/MapView.tsx` | I |
| [x] | GPS no início e no fim | `components/PlaceField.tsx` | C + I |
| [~] | Frase livre separada pela IA ("farmácia perto do Colombo e depois Belém") | `lib/server/ai.ts` | S + I |

## IA

| Feito | Recurso | Origem | Destino |
|---|---|---|---|
| [~] | Comentário da ordem (Gemini, Groq de reserva), validado | `lib/server/ai.ts` | S |
| [x] | Sugestão conferida com os tempos reais antes de virar botão | `lib/ai-client.ts` | M |
| [x] | Símbolo de IA (estrelas + IA/AI, borda azul) só no que vem da IA | `components/` | I |
| [x] | A tela nunca espera a IA | `components/RoutePlanner.tsx` | I |

## Abrir e compartilhar

| Feito | Recurso | Origem | Destino |
|---|---|---|---|
| [x] | Rota inteira no Google Maps (dividida em partes, 9 pontos no PC, 3 no celular) | `lib/export.ts` | M |
| [~] | Navegar até a próxima no Google Maps, Waze, Apple Maps | `lib/export.ts` | M + C (abrir app/navegador) |
| [x] | Copiar rota em texto com horários, no idioma da interface | `lib/export.ts` | M + I |
| [x] | Compartilhar (folha do Android; no PC, copiar link) | `components/ActionsPanel.tsx` | C |
| [x] | Link da rota nos dois formatos, com `@min`, `l`, `c`, `b20`, `s`, `-`, `d…`/`a…`; links antigos com `!` e `^` | `lib/share-link.ts` | M `share_link.rs` |
| [x] | Abrir o link no app (App Links / `rotas://` / `routes://`, folha Compartilhar, modal `+` e soltar link no PC) | `app/r/[[...rota]]` | C + I |
| [x] | Relatório de saída em PDF A4 (mapa, sequência, horários, km, pausas, IA) | `lib/pdf-report.ts`, `lib/pdf-file.ts` | M (`printpdf`/`typst`) + I (imagem do mapa) |

## Modo viagem

| Feito | Recurso | Origem | Destino |
|---|---|---|---|
| [x] | Aviso "não é um GPS de navegação" (Ciente) | `components/TripWarningDialog.tsx` | I |
| [x] | Seta deslizando entre leituras, grudada na via, na mão certa | `lib/route-progress.ts`, `lib/trip.ts` | M + I |
| [x] | 3D, zoom de perto andando, visão geral parado, bússola | `components/MapView.tsx` | I |
| [~] | Começou no meio do caminho: linha começa onde está, saída deduzida | `lib/trip.ts` | M |
| [x] | Linha percorrida some; tempo e km ao vivo até a próxima | `lib/route-progress.ts` | M + I |
| [x] | Desvio: 2 leituras fora (60–150 m) → rota nova no sentido do carro | `lib/trip.ts` | M |
| [x] | Recálculo a cada 2 min ou 3 km | `lib/trip.ts` | M |
| [x] | Chegada 30–60 m, passou a até 70 m e se afastou conta | `lib/trip.ts` | M |
| [x] | Chegada magnética com bandeira; volta a seta a ~60 m | `components/MapView.tsx` | I |
| [x] | "Seguindo para a próxima parada?" a 1 km da parada | `components/LeaveStopDialog.tsx` | M + I |
| [x] | Cabeçalho do celular com 3 telas (próxima, totais, velocidade) | `components/RoutePlanner.tsx` | I |
| [x] | "Parada X concluída" deslizando no cabeçalho | `components/RoutePlanner.tsx` | I |
| [x] | Pausar, encerrar, retomar marcando a parada | `components/RoutePlanner.tsx` | M + I |
| [x] | Camadas: a ida por cima da volta na mesma via | `components/MapView.tsx` | I |
| [x] | Viagem de teste (carro simulado, 150 km/h), num menu de desenvolvedor | `components/RoutePlanner.tsx` | M + I |
| [x] | GPS com a tela apagada, notificação fixa/interativa a 1 km, tela acesa e brilho alto na viagem (**novo no app**) | — | C (Kotlin) + I |
| [x] | Exploração livre do mapa em 3D durante a viagem + botão **Centralizar** ao lado da bússola (**novo no app**) | — | I `MapView.tsx` |

## Depois da viagem

| Feito | Recurso | Origem | Destino |
|---|---|---|---|
| [~] | Estatísticas previsto × real, paradas, tempo parado, velocidade média | `lib/trip-track.ts`, `components/TripStatsDialog.tsx` | M + I |
| [~] | Relatório final em PDF com gráficos e análise da IA | `lib/pdf-report.ts` | M |
| [x] | Estatísticas anônimas por e-mail (opcional, 30 min entre envios, cópia em CC, agradecimento ao enviar) | `lib/trip-report.ts`, `lib/server/mailer.ts` | S + I |
| [ ] | Dados técnicos do aparelho no envio | `lib/device-info.ts` | C |

## Interface e preferências

| Feito | Recurso | Origem | Destino |
|---|---|---|---|
| [x] | 4 idiomas (pt-BR, pt-PT, en-GB, es-ES), idioma do aparelho | `lib/messages/*` | I (dicionários já copiados) |
| [x] | Tema claro/escuro/sistema, tamanho do texto (14–20 px) | `lib/settings.ts` | I |
| [x] | Blocos arrastáveis com ímã nas bordas, voltar ao padrão | `lib/block-layout.ts`, `components/useBlockDrag.ts` | I |
| [x] | Blocos recolhíveis com resumo | `components/CollapsibleCard.tsx` | I |
| [~] | Gaveta no celular | `components/RoutePlanner.tsx` | I |
| [x] | Tutorial de primeira vez (Pular tutorial; rever em Ajuda) | `components/Tour.tsx` | I |
| [x] | Sobre: autoria, serviços e estado de cada um, informações técnicas | `components/AboutDialog.tsx` | I |
| [x] | Continuar de onde parou / começar nova rota | `components/ResumeDialog.tsx` | M (store) + I |
| [x] | Guardar rota, horário, travas, concluídas, pausas, permanência, preferências | `lib/route-state.ts` | M (SQLite) |
| [x] | Etiquetas de tempo e distância nos trechos (2D), sem sobrepor | `components/MapView.tsx` | I |
| [x] | Clique num trecho mostra distância e tempo; outros semitransparentes | `components/MapView.tsx` | I |
| [x] | Reenquadra no espaço livre entre os blocos | `components/MapView.tsx` | I |

## Segurança e privacidade (mantidas)

- O servidor recebe só coordenadas e minutos; a IA só nomes, ordem e minutos.
- Link da rota só aceita coordenadas, minutos, pausas e hora.
- Sem conta, sem rastreamento; tudo fica no aparelho (agora em SQLite).
- Chaves nunca empacotadas no app.
- Interface com CSP estrita do Tauri (`script-src 'self'`, conexões só com os
  servidores de mapa); a internet de verdade passa pelo motor.

## Notas da fase 1 (motor)

A fase 1 está fechada: o motor (`crates/rotas-core`) tem 151 testes passando, `clippy` e `fmt` limpos.

- `[x]` = a lógica está no motor e os testes passam. `[~]` = a lógica e a leitura das respostas estão testadas,
  mas falta a chamada de rede de verdade (precisa de chave ou da ponte `/api/v1` do site, fase 2) ou a parte
  da interface (fase 3).
- **No motor:** coordenadas, links de mapas, links curtos (lista fixa, cada redirecionamento conferido), link da
  rota, travas, pausas, horários, "chegar até", matriz (TomTom, OpenRouteService, estimativa), traçado sem balsa,
  planejamento completo, busca, sugestões, cache (memória e SQLite), resiliência, Google Maps/Waze/Apple,
  IA (provedores, validação, conferência da sugestão), progresso na rota, viagem (chegada, desvio, recálculo,
  direção, estatísticas) e o registro das estatísticas anônimas.
- **Fora do motor, de propósito:** o servidor demo do OSRM (o site só o usa em desenvolvimento; a política dele
  não permite produção) e o texto de "Copiar rota" (depende dos textos de cada idioma, fica na interface).
- **Ficam para outras fases:** PDF (precisa da imagem do mapa, interface), e-mail das estatísticas (servidor),
  informações técnicas do aparelho (casca), a lógica de tela do modo viagem (cabeçalho, aviso a 1 km da parada,
  viagem do meio do caminho, pausar/retomar) e armazenamento da rota guardada.
- **Diferença do site:** o motor aceita hora local que não existe no fuso do aparelho (pulo do horário de verão),
  que o site recusava. Quem resolve o fuso é o planejamento.
- **O que ainda não foi exercitado:** nenhuma chamada de rede real (TomTom, ORS, Nominatim, Gemini, Groq).
  Os pedidos e as respostas estão testados com exemplos.
