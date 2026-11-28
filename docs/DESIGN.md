# Design dos apps

**O app é o site, como ele é hoje, só que instalado e com acabamento de app.**
Os mesmos blocos, nos mesmos lugares, com os mesmos textos, controles e fluxo.
Quem usa o site abre o app e já sabe usar. Não é uma cópia do Google Earth: o
Earth é só **inspiração para o acabamento** (o mapa que vira globo ao afastar,
painéis translúcidos sobre o mapa, câmera que desliza em vez de pular).

## 1. Referências

- **O site (0.8.2) é a referência principal**: layout, blocos, ordem dos
  controles, textos dos 4 idiomas, cores, fontes, ícones e comportamentos
  (capturas em `Web/project-gps-route-planner/docs/screenshots`).
- **Google Earth, só como inspiração de acabamento**: ao afastar o zoom o mapa
  vira globo com atmosfera; blocos translúcidos com desfoque sobre o mapa;
  câmera suave; vista 3D com relevo como opção de camada.
- **Apps do Windows 11**: barra de título integrada, Mica, cantos de 8 px.

## 2. Layout (igual ao site)

```text
┌──────────────────────────────────────────────────────────────────────────┐
│ ◉ Planejador de Rotas                                           — ▢ ✕   │  ← barra integrada (Windows)
├──────────────────────────────────────────────────────────────────────────┤
│                                                      ⚙ ┌───────────────┐│
│                                                      ? │ Início e fim  ││
│                     MAPA (tela inteira)              + ├───────────────┤│
│                 vira globo ao afastar o zoom         − │ Paradas (3/20)││
│                                                      ◫ ├───────────────┤│
│ ┌──────────────┐                                       │ Abrir e       ││
│ │ Resumo       │                                       │ compartilhar  ││
│ │ 2 h 17 min   │                                       └───────────────┘│
│ └──────────────┘                                                     ⓘ  │
└──────────────────────────────────────────────────────────────────────────┘
```

- **Os quatro blocos do site**, com o mesmo conteúdo e na mesma posição
  padrão: *Início e fim*, *Paradas* e *Abrir e compartilhar* na coluna da
  direita; *Resumo* embaixo à esquerda. Recolhíveis com resumo, arrastáveis
  pelo título com ímã nas bordas, "voltar ao lugar padrão" nas Configurações.
- **Botões do mapa** onde estão no site (configurações, ajuda, zoom, bússola
  na viagem, ⓘ da atribuição). O único botão novo é o de **camadas** (◫: mapa,
  satélite, relevo), no mesmo grupo e no mesmo formato dos outros.
- **Modais, tutorial, Sobre, Configurações, diálogos da viagem**: os mesmos do
  site, com o acabamento do app.
- **O que muda é só o acabamento**: blocos translúcidos com desfoque, sombras e
  cantos no padrão do Windows 11, animações suaves e o mapa que vira globo ao
  afastar. O app abre vazio, como o site, mostrando o globo; quando a rota é
  definida, a câmera voa até ela.
- **Recursos novos** (rotas salvas, histórico etc.) entram **dentro** desse
  layout, como ação num bloco existente ou item nas Configurações. Sem trilho
  lateral, sem telas novas, a menos que você peça.
- **No celular**, exatamente como o site: mapa inteiro, blocos na gaveta de
  baixo e o cabeçalho da viagem.


## 3. Barra de título integrada

**Windows** (obrigatório):

- Janela sem decoração do sistema (`decorations: false`), com a barra desenhada
  pelo app: ícone e nome à esquerda
  e os três botões do sistema à direita, com o tamanho e as cores do Windows 11
  (o fechar fica vermelho `#c42b1c` ao passar o mouse).
- **Snap Layouts**: passar o mouse no maximizar abre o menu de layouts do
  Windows 11. Isso exige responder `HTMAXBUTTON` ao `WM_NCHITTEST`; o plugin
  `tauri-plugin-decorum` faz isso e cria os botões nativos. Conferir na fase 3
  se o Tauri já oferece isso sozinho (`titleBarStyle` para Windows) antes de
  depender do plugin.
- Arrastar pela barra (`data-tauri-drag-region`), duplo clique maximiza,
  `Alt+Espaço` abre o menu da janela, cantos arredondados do sistema mantidos.
- Fundo **Mica** (`windowEffects: ["mica"]`) na barra; os blocos
  sobre o mapa usam acrílico simulado (fundo da superfície a 82% + desfoque).
  No Windows 10 (sem Mica), cor sólida da superfície.
- Janela sem foco: textos da barra ficam em `--muted`, como nos apps do sistema.

**Linux**: decoração do sistema por padrão (respeita GNOME e KDE). A barra
integrada fica como opção, com os botões à direita ou à esquerda conforme o
`gtk-decoration-layout`.

**Android**: *edge-to-edge*; a barra de status fica sobre o mapa com ícones
escuros ou claros conforme o tema; a barra de navegação na cor da gaveta.

## 4. Cores e tipografia

Tokens do site (`globals.css`), sem mudar os valores, para o app e o site
parecerem da mesma família:

| Token | Claro | Escuro |
|---|---|---|
| `--page` | `#e9e7e3` | `#0f0e0d` |
| `--surface` | `#ffffff` | `#1b1a18` |
| `--surface-2` | `#f6f5f2` | `#22211f` |
| `--line` | `#e6e3de` | `#2e2c29` |
| `--ink` | `#1c1b19` | `#f1efeb` |
| `--muted` | `#6d675f` | `#a39d94` |
| `--accent` | `#2456d6` | `#7c9cff` |

Novos tokens do app: `--glass` (superfície a 82% para os blocos sobre o mapa),
`--titlebar-h: 40px`, `--radius: 8px` (cantos do Windows 11),
`--radius-lg: 12px`.

- **Fonte**: a mesma do site (Roboto, com Segoe UI de reserva). Números com
  algarismos tabulares em horários e km.
- **Cores dos trechos**: as mesmas do site, para quem já usa reconhecer.
- **Escuro de verdade** no mapa: estilo escuro próprio (não um filtro), e o
  globo escuro com a atmosfera mais discreta.

## 5. Movimento

- **Voo de câmera** (`flyTo`) só quando a rota muda de lugar (o reenquadramento
  do site, mas deslizando); 1.2–2 s. Dentro da mesma cidade, `easeTo` curto.
- Painéis abrem em 160 ms, sem mola nem rebote. Nada pisca nem pulsa, exceto a
  posição do carro na viagem.
- `prefers-reduced-motion`: sem voo; a câmera pula direto.

## 6. Ícones

- Os mesmos ícones do site (traço único, mesmo peso). Ícones novos, como o de
  camadas, seguem o mesmo desenho. Nada de emoji como ícone na interface.
- Ícone do app: o "S" da rota sobre o azul `#2456d6` (o mesmo do site), com
  versão adaptativa e monocromática para o Android 13+.

## 7. Regras para não ter cara de IA

O app não pode parecer gerado. Na prática:

- **Sem** gradiente roxo/azul, brilho neon, vidro em tudo, cartões com sombra
  enorme, cantos de 24 px, ícones dentro de círculos coloridos.
- **Sem** textos genéricos ("Descubra o poder de…", "Sua jornada começa aqui",
  "✨ Inteligente"). Textos curtos, no tom do site: diretos e concretos
  ("Defina o início da rota").
- **Sem** emoji na interface.
- **Sem** tela de boas-vindas com ilustração 3D; o app abre como o site, pronto
  para usar.
- **Densidade de ferramenta**: listas compactas (linha de 44 px), números
  alinhados, informação antes de decoração.
- **Detalhes que mostram cuidado**: estados vazios úteis, foco de teclado
  visível, atalhos mostrados nos menus, desfazer em vez de "Tem certeza?",
  carregamento sem *spinner* sempre que der (esqueleto ou valor anterior
  esmaecido).
- O símbolo de IA (estrelas + IA/AI, borda azul) aparece **só** no que vem da IA.
- Todo layout passa por revisão em captura de tela (claro e escuro, 1366×768,
  1920×1080, 2560×1440 e um celular de 360 px) antes de fechar cada fase.

## 8. Acessibilidade

Contraste AA, tudo alcançável pelo teclado, leitores de tela (Narrador, Orca,
TalkBack) com nomes em todos os botões, tamanho do texto de 14 a 20 px (como no
site), áreas de toque de 48 dp no Android.

## Tamanho da interface por resolução

Tudo é em `rem` e a base é 14 px. `app/src/lib/ui-scale.ts` ajusta a fonte da
raiz: até 1440 px reais de altura fica em 100%; acima disso (4K) diminui na
proporção, com piso de 80%. Atalhos: Ctrl + e Ctrl - ajustam, Ctrl 0 volta ao
automático (guardado em `rotas:ui-scale`). Larguras dos blocos também em `rem`.
