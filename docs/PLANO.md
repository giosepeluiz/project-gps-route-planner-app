# Apps para Windows, Linux e Android: plano

Plano dos apps instaláveis do **Planejador de Rotas** (Windows, Linux e Android),
com um **motor em Rust** e **exatamente o que o site faz hoje** (versão 0.8.2):
a mesma tela, os mesmos blocos e o mesmo fluxo. Muda só o acabamento, moderno
e inspirado no Google Earth (mapa que vira globo ao afastar, blocos
translúcidos, câmera suave), sem copiar o Earth.

Estado: **preparação** (versão 0.1.0 dos apps). Nada compilado nem publicado
ainda. O site continua em `G:\My Drive\Desenvolvimento\Web\project-gps-route-planner`
e no GitHub (`giosepeluiz/project-gps-route-planner`); este projeto é separado,
como ficou decidido na 0.8.2 do site.

Documentos ligados a este:

| Documento | O que tem |
|---|---|
| [PARIDADE.md](PARIDADE.md) | Tudo o que o site faz e onde cada coisa mora no app (motor Rust ou interface) |
| [DESIGN.md](DESIGN.md) | Visual: layout igual ao site, acabamento inspirado no Earth, barra de título integrada, regras para não ter cara de IA |
| [RECURSOS.md](RECURSOS.md) | Novos recursos sugeridos, por prioridade |
| [AMBIENTE.md](AMBIENTE.md) | O que instalar e como montar o ambiente de build |

---

## 1. Princípios

1. **O motor é Rust.** Algoritmo da ordem, matriz de tempos, traçado, busca,
   leitura de coordenadas e links, link da rota, modo viagem (mapa-matching,
   chegada, desvio), estatísticas, PDF e armazenamento ficam num crate Rust,
   `rotas-core`, testado sozinho. A interface só desenha e conversa com ele.
2. **Uma interface para os três sistemas.** React + TypeScript + MapLibre,
   empacotada no app (nada de site embrulhado). O layout é o do site: blocos
   sobre o mapa no computador, gaveta no celular.
3. **A ordem das paradas vem do algoritmo, nunca da IA** (regra do site).
4. **Nada de Google** para mapa, rota ou busca (regra do site). Os links para
   abrir no Google Maps, Waze e Apple Maps continuam.
5. **As chaves não ficam no app.** Nenhuma chave da TomTom, Gemini, Groq ou
   Resend é empacotada (um APK ou EXE se abre em minutos). Ver a seção 4.
6. **Funciona sem internet no que dá.** A rota salva, o último cálculo, o
   histórico e o algoritmo funcionam sem sinal; só os tempos com trânsito, a
   busca e a IA precisam de rede.
7. **Cara de app do sistema**: barra de título integrada no Windows, Mica,
   atalhos de teclado, arquivos salvos onde o sistema espera, botão voltar e
   notificações no Android.

## 2. Arquitetura

```text
┌──────────────────────────────────────────────────────────────────┐
│ Interface (app/src): React 19 + TypeScript + Tailwind 4          │
│  ├─ Globo e mapa: MapLibre GL JS (projeção globe, terreno, 3D)   │
│  ├─ Painéis, gaveta, diálogos, tutorial, 4 idiomas               │
│  └─ api.ts: única porta para o motor (invoke + eventos Tauri)    │
└───────────────▲──────────────────────────────────┬───────────────┘
                │ eventos (posição, progresso)     │ comandos (planejar, buscar…)
┌───────────────┴──────────────────────────────────▼───────────────┐
│ Casca Tauri 2 (app/src-tauri): janela, barra de título, Mica,    │
│ bandeja, links rotas://, diálogos de arquivo, notificações,      │
│ plugin Android de GPS em segundo plano (Kotlin)                  │
└───────────────────────────────┬──────────────────────────────────┘
                                │ chamadas Rust diretas
┌───────────────────────────────▼──────────────────────────────────┐
│ Motor (crates/rotas-core): Rust puro, sem Tauri                  │
│  solver · matrix · geometry · geocode · coords/map-urls ·        │
│  share-link · breaks · plan · trip (matching, chegada, desvio) · │
│  stats · report (PDF) · store (SQLite) · cache · resiliência     │
└───────────────────────────────┬──────────────────────────────────┘
                                │ HTTPS (reqwest + rustls)
          ┌─────────────────────┴──────────────────────┐
          │ Ponte do site (rotas.arqueirover.de/api/*)  │  ← chaves ficam aqui
          │ ou chave própria do usuário (no cofre do SO)│
          └────────────────────────────────────────────┘
```

### 2.1 Por que Tauri 2

| Opção | Veredito |
|---|---|
| **Tauri 2 + React + MapLibre** (escolhida) | Motor em Rust de verdade, um só código para Windows, Linux e Android, instaladores de ~10 MB, MapLibre já faz globo, terreno e prédios 3D. Reaproveita muito do site (textos dos 4 idiomas, estilos, componentes). |
| Rust puro com Slint, egui ou Iced | Interface 100% Rust, mas não existe um globo vetorial pronto; seria construir um motor de mapa do zero. Meses de trabalho só para chegar ao que o MapLibre já faz. |
| Dioxus | Também usa WebView no desktop e no Android; ecossistema de plugins nativos (GPS em segundo plano) bem menor que o do Tauri. |
| Capacitor no Android (plano da 0.8.1) | Plugins de GPS maduros, mas o motor teria de ser JavaScript ou compilado à parte. Com o Tauri, o mesmo crate Rust roda nos três. O GPS em segundo plano vira um plugin Kotlin próprio (seção 5). |

WebView usado: **WebView2** (Chromium) no Windows, **WebKitGTK 4.1** no Linux e
**Android System WebView** (Chromium) no Android. O WebKitGTK é o mais lento com
WebGL: o globo no Linux precisa de teste cedo (fase 1) e tem um modo leve
(sem terreno nem prédios 3D) se a placa de vídeo não aguentar.

### 2.2 Estrutura do repositório

```text
Cargo.toml                 workspace Rust
crates/
  rotas-core/              o motor (lib), testes em Rust
app/
  package.json             interface (Vite + React + TS)
  src/                     componentes, globo, i18n, api.ts
  src-tauri/               casca Tauri: janela, comandos, plugins, ícones
    gen/android/           projeto Android (gerado por `tauri android init`)
docs/                      este plano e os outros documentos
.github/workflows/         CI: testes do motor e builds dos três sistemas
```

### 2.3 Comandos do motor (interface ⇄ Rust)

Todos tipados com `serde` dos dois lados (tipos TS gerados com `specta`/`tauri-specta`):

| Comando | Faz |
|---|---|
| `plan_route(req)` | Matriz → algoritmo → trechos, horários, fonte, geometria (igual ao `POST /api/plan`) |
| `parse_place(text)` | Coordenadas, links de 10 apps, `geo:`, e manda para a busca se for texto |
| `geocode(q)` · `suggest(q)` · `reverse(lat,lng)` | Busca, sugestões enquanto digita, nome da zona |
| `resolve_short_link(url)` | Links curtos (`maps.app.goo.gl`…) só na lista fixa de domínios |
| `share_link(route)` · `open_shared(url)` | Monta e lê o link `/r/…` e `?s=…` |
| `trip_start/pause/resume/stop` | Liga o modo viagem; posições chegam como evento `trip://fix` |
| `trip_stats()` · `export_pdf(kind, path)` | Estatísticas e relatórios de saída e final |
| `routes_list/save/delete` · `history_list` | Rotas salvas e viagens passadas (SQLite) |
| `ai_review(route)` · `ai_parse(text)` · `ai_trip_analysis(stats)` | IA, sempre pela ponte do site |
| `settings_get/set` | Configurações (idioma, tema, texto, permanência padrão, blocos) |

Eventos do motor para a interface: `trip://fix` (posição já casada com a via),
`trip://arrived`, `trip://left-stop`, `trip://rerouted`, `plan://progress`.

## 3. Mapa

O mapa é **o do site**: mesmo estilo, mesmas linhas coloridas por trecho,
etiquetas de tempo e distância, pinos A/B/números, clique, botão direito,
reenquadramento no espaço livre e todo o modo viagem. O acabamento ganha
inspiração do Google Earth, sem copiá-lo:

- **MapLibre GL JS 6** com `projection: "globe"`: de perto é o mesmo mapa
  plano do site; ao afastar o zoom vira globo, com atmosfera. O app abre vazio
  como o site, mostrando o globo, e a câmera desliza até a rota quando ela é
  definida (em vez de pular).
- **Camadas** (um botão novo, no mesmo grupo e formato dos botões do site):
  - *Mapa*: OpenFreeMap Liberty (o mesmo do site, padrão).
  - *Satélite*: imagem de satélite com nomes por cima. Fonte a decidir
    (seção 9): EOX Sentinel-2 cloudless (gratuita, com atribuição) ou MapTiler
    Satellite (chave da ponte, plano gratuito).
  - *Relevo*: terreno 3D com o DEM aberto da AWS (Terrarium) e sombreamento.
  - *Trânsito*: opcional, gasta cota da TomTom (desligado por padrão).
- **Rota**: igual ao site (trechos coloridos, pinos, A e B ou ida e volta);
  no relevo 3D, a linha fica colada no terreno.
- **Modo viagem** no Android igual ao site (seta, 3D, zoom de perto,
  bússola); no computador fica disponível, mas a ênfase é o planejamento.

## 4. Chaves e serviços (TomTom, IA, e-mail)

O site guarda as chaves no servidor da Vercel. O app não pode carregá-las.
Proposta, em duas partes:

1. **Ponte do site (padrão).** Rotas novas e enxutas no site, só para os apps:
   `POST /api/v1/matrix`, `/api/v1/route-geometry`, `/api/v1/suggest`,
   `/api/v1/geocode`, `/api/v1/reverse`, `/api/v1/resolve`, `/api/v1/ai/*`,
   `/api/v1/trip-report`. O app chama de dentro do Rust (sem navegador, então
   **não precisa de CORS**). Cada pedido leva um cabeçalho `X-Rotas-App` com a
   versão, continua com limite por IP e validação zod, e depois ganha
   *Play Integrity* (Android) para saber que vem do app oficial.
   O algoritmo roda **no aparelho**: o servidor só devolve tempos e traçados.
2. **Chave própria (opcional, avançado).** Em Configurações → Serviços, a pessoa
   pode colar a própria chave da TomTom/Gemini/Groq; ela fica no **cofre do
   sistema** (Credential Manager no Windows, Secret Service no Linux, Keystore
   no Android, pelo crate `keyring`) e o motor chama os serviços direto.

Sem rede ou com a ponte fora do ar, vale a cadeia do site: TomTom → ORS →
estimativa por distância (linha reta × 1.4 a 35 km/h), sempre identificada.

Busca de endereços: Nominatim direto do app (1 pedido por segundo, com o
`User-Agent` do app), TomTom pela ponte como reserva e para as sugestões.

## 5. Android

- **Tauri 2 mobile**, `minSdk 26`, `targetSdk` o exigido pela Play no ano.
- **GPS em segundo plano**: plugin Tauri próprio em Kotlin
  (`tauri-plugin-rotas-location`), com *Foreground Service* do tipo `location`,
  `FusedLocationProviderClient` e notificação fixa com a próxima parada e os
  botões **Pausar** e **Cheguei**. As posições vão para o motor Rust, que faz
  o casamento com a via e manda o resultado à interface.
- **Tela acesa** na viagem (`FLAG_KEEP_SCREEN_ON`), **vibração** na chegada,
  **botão voltar** (fecha diálogo → recolhe a gaveta → sai), *edge-to-edge*
  com barras na cor do mapa, ícone adaptativo e monocromático.
- **App Links** em `https://rotas.arqueirover.de/r/*`: quem tem o app abre nele.
  O site publica `/.well-known/assetlinks.json`.
- **Compartilhar** pela folha do Android; **PDF** salvo em Downloads e aberto
  pela folha de compartilhamento.

## 6. Windows e Linux

- **Windows**: barra de título própria, integrada ao app (ver
  [DESIGN.md](DESIGN.md)), com os botões do sistema e o menu de *Snap Layouts*
  ao passar o mouse no maximizar; fundo **Mica**; Segoe UI Variable; ícone na
  bandeja durante a viagem; *Jump List* com "Nova rota" e as rotas salvas;
  notificações do sistema; link `rotas://` registrado pelo instalador.
- **Linux**: segue o tema claro/escuro do sistema; decoração da janela pelo
  sistema por padrão (GNOME, KDE), com a barra integrada como opção nas
  Configurações; `.desktop` com o esquema `rotas://`.
- **Atalhos** (os dois): `Ctrl+F` vai para o campo de parada,
  `Ctrl+N` nova rota, `Ctrl+S` salvar rota, `Ctrl+L` copiar link, `Ctrl+P`
  relatório, `Ctrl+Z` desfazer, `F11` tela cheia, `Esc` fecha diálogo.
- **Arrastar e soltar** arquivos CSV, GPX e KML no mapa para importar paradas (recurso novo, ver RECURSOS.md).
- **Atualização automática** assinada (plugin `updater` do Tauri, pelos
  Releases do GitHub).

## 7. Distribuição

| Sistema | Formatos | Onde |
|---|---|---|
| Windows | NSIS `.exe` e MSI; MSIX depois | GitHub Releases; Microsoft Store (assina de graça) |
| Linux | AppImage, `.deb`, `.rpm`; Flatpak depois | GitHub Releases; Flathub depois |
| Android | AAB (loja) e APK | Google Play (teste interno → produção); APK nos Releases |

**CI (GitHub Actions)**: a cada push, testes do motor (`cargo test`), lint e
testes da interface. A cada tag `app-vX.Y.Z`, builds dos três sistemas com
`tauri-action`, assinatura com chaves dos segredos do repositório e Release
com as notas do histórico.

**Google Play**: GPS em segundo plano exige a declaração de localização (vídeo
do uso e aviso claro dentro do app antes de pedir a permissão) e o formulário
de Segurança dos dados (a localização não sai do aparelho; só as coordenadas
das paradas vão para o cálculo).

## 8. Fases

| Fase | Entrega | Pronto quando |
|---|---|---|
| **0. Preparação** *(este commit)* | Plano, paridade, design, recursos, ambiente; workspace Rust com o algoritmo já portado e testado; casca Tauri e interface mínima | `cargo test -p rotas-core` passa e o app abre uma janela com a barra integrada |
| **1. Motor** *(feita)* | Port para Rust de coordenadas, links, link da rota, pausas, plano, matriz de tempos, traçado, busca, IA, viagem, cache e resiliência | 151 testes do motor passando; falta exercitar a rede de verdade (fase 2) |
| **2. Ponte no site** | Rotas `/api/v1/*` no site, com limite e validação | o motor calcula uma rota real de Lisboa pela ponte |
| **3. Interface do computador** | A tela do site (blocos arrastáveis, mapa com globo ao afastar, camadas), paradas (travas, permanência, pausas, chegada numa parada), Resumo, IA, Abrir e compartilhar, configurações, tutorial, 4 idiomas, barra integrada e Mica | o app do Windows, lado a lado com o site, tem a mesma tela e faz tudo o que ele faz no planejamento |
| **4. Android** | Layout de gaveta, modo viagem completo, plugin de GPS em segundo plano, notificação fixa, App Links | uma viagem real com o celular no bolso |
| **5. Linux e acabamento** | AppImage/deb/rpm, teste do globo no WebKitGTK, PDF, importação CSV/GPX/KML, rotas salvas e histórico | os três sistemas com paridade total ([PARIDADE.md](PARIDADE.md) toda marcada) |
| **6. Lojas e CI** | Assinaturas, atualização automática, Play, Microsoft Store | uma tag gera e publica tudo |
| **7. Novos recursos** | Pela ordem de [RECURSOS.md](RECURSOS.md) | — |

A versão 1.0 dos apps marca a paridade com o site mais o modo viagem testado
na rua no Android.

## 9. Decisões que dependem de você

1. **Repositório no GitHub**: um novo (proposta: `giosepeluiz/project-gps-route-planner-app`)
   ou uma pasta `apps/` dentro do repositório do site?
2. **Chaves**: a ponte do site (recomendado) com a opção de chave própria, ou
   só chave própria?
3. **Imagem de satélite**: EOX Sentinel-2 cloudless (gratuita, resolução de
   10 m, boa para o globo, fraca de perto) ou MapTiler Satellite (bem mais
   nítida, precisa de chave e tem cota)?
4. **Identificador do app**: `de.arqueirover.rotas` (definitivo depois de ir
   para a Play).
5. **Nome nas lojas**: Planejador de Rotas / Planeador de Rotas / Route
   Planner / Planificador de Rutas.
6. **Contas**: Google Play (taxa única de US$ 25) e Microsoft Store (gratuita
   para pessoa física).
7. **Modo viagem no computador**: só planejamento (recomendado) ou viagem
   também num notebook?
8. **Quais novos recursos entram primeiro** ([RECURSOS.md](RECURSOS.md)).
