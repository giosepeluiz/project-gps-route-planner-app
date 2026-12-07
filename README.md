<div align="center">

<img src="app/app-icon.svg" width="112" alt="Ícone do Routes Planner">

# Routes Planner · Planejador de Rotas · apps

### A melhor ordem para as suas paradas de carro, agora como aplicativo para Windows, Linux, macOS e Android.

[![Versão](https://img.shields.io/badge/versão-0.4.4%20beta-f59e0b?style=for-the-badge)](https://github.com/giosepeluiz/project-gps-route-planner-app/releases)
[![Site](https://img.shields.io/badge/versão%20web-rotas.arqueirover.de-2456d6?style=for-the-badge&logo=vercel&logoColor=white)](https://rotas.arqueirover.de)
[![Tauri](https://img.shields.io/badge/Tauri-2-24c8db?style=for-the-badge&logo=tauri&logoColor=white)](https://tauri.app)
[![Rust](https://img.shields.io/badge/motor-Rust-b7410e?style=for-the-badge&logo=rust&logoColor=white)](https://www.rust-lang.org)
[![Licença MIT](https://img.shields.io/badge/licença-MIT-6ccb5f?style=for-the-badge)](LICENSE)

**[📥 Baixar](#-baixar-e-instalar)** · **[✨ O que faz](#-o-que-os-apps-fazem)** · **[🖼️ Telas](#️-telas)** · **[🔐 Privacidade](#-privacidade-e-segurança)** · **[🛠️ Desenvolvedores](#️-para-desenvolvedores)** · **[📜 Histórico](#-histórico-de-versões)**

<img src="docs/screenshots/01-pc-planejamento-claro.png" width="860" alt="Routes Planner no Windows, tema claro: mapa de Lisboa com a rota colorida pelas ruas, lista de paradas e Resumo">

</div>

> 🇬🇧 **English summary:** *Routes Planner* is the desktop and mobile app of the route planner at [rotas.arqueirover.de](https://rotas.arqueirover.de). It finds the best order for a car trip with up to 20 stops using real traffic times, draws the road route, and shows arrival and departure times at each stop. Compared with the website it adds a local route library, a turn-by-turn-style trip mode with background GPS, notifications and automatic updates from GitHub. The engine is written in Rust (Tauri 2), the interface speaks Brazilian and European Portuguese, British English and Spanish, and no service key ever ships inside the app. Open source under the MIT license.

---

## 👋 Olá!

O [Planejador de Rotas](https://rotas.arqueirover.de) responde a uma pergunta simples: **em que ordem fazer as minhas paradas de carro para perder menos tempo?** Você informa o início, as paradas e, se quiser, um fim diferente. Ele calcula a melhor ordem com o **trânsito real**, desenha o caminho **pelas ruas** e mostra a que horas você chega e sai de cada lugar.

Este repositório tem os **aplicativos instaláveis**. O site é outro projeto, [giosepeluiz/project-gps-route-planner](https://github.com/giosepeluiz/project-gps-route-planner), e os apps fazem tudo o que ele faz (versão 0.8.2 do site, a base da paridade) e mais o que só um aplicativo permite: **guardar as suas rotas no próprio aparelho**, acompanhar a viagem com o **GPS em segundo plano**, **avisar por notificação** e **atualizar sozinho** pelo GitHub.

É um projeto pessoal, sem conta, sem senha e sem anúncios. Está em **beta**.

## ✨ O que os apps fazem

| | |
|---|---|
| 🧭 **Melhor ordem de verdade** | Até 10 paradas, a ordem exata (a mais rápida possível); de 11 a 20, uma heurística muito boa. A ordem vem **sempre do algoritmo**, nunca da IA |
| 🚦 **Trânsito real** | Tempos com trânsito ao vivo ou histórico, pelo servidor do site; sem rede, o app planeja com uma estimativa por distância |
| 🛣️ **Traçado pelas ruas** | Cada trecho numa cor, com a pílula de tempo e distância sobre o traço; curvas e rotundas suavizadas |
| ⏱️ **Tempo em cada parada** | Diga quanto fica em cada lugar; chegadas, saídas e o total se ajustam. Pausa para descanso com ícone de café |
| 🔒 **Ordem manual** | Arraste uma parada e ela fica travada; o resto continua otimizado em volta. **Chegar até** numa parada específica |
| ✏️ **Nome nas paradas** | Dois cliques (dois toques no celular) para dar um apelido a qualquer parada |
| 🚗 **Modo viagem** | Seta em 3D deslizando pelo GPS, câmera de perto, tempo restante pelo ritmo real, recálculo ao sair da rota, pausa automática nas paradas |
| 🔔 **Notificações (Android)** | Card fixo da viagem e avisos de mudança de rota, chegada e próxima parada, mesmo com a tela apagada. Desligadas por padrão |
| ☀️ **Tela sempre acesa** | Durante a viagem a tela não apaga e o brilho sobe (configurável) |
| 🗂️ **Biblioteca de rotas (PC)** | Rotas salvas no banco **local**, com miniatura do mapa, busca, filtros, ordenação, agrupamento por data, tempo, distância, região, paradas ou tipo e quatro modos de exibição |
| 🪟 **Gestor em janela (PC)** | Arraste, redimensione, fixe e maximize; a posição fica guardada |
| 📊 **Estatísticas da viagem** | Previsto × real, com os **aditivos** quando a rota muda no caminho; relatório anônimo opcional por e-mail, só com consentimento |
| 🔗 **Links da rota** | Abra links `rotas.arqueirover.de`, `routes://` e `rotas://` direto no app; no PC, arraste o link para a janela; no Android, o app aparece no menu **Compartilhar** |
| 📲 **Navegação no seu app** | Abra a rota no Google Maps, Waze ou Apple Maps (só links externos; o app não usa Google para mapa, rota ou busca) |
| 📄 **Relatório em PDF** | Documento formal com mapa, sequência de paradas, horários e quilômetros |
| 🔄 **Atualização automática** | O app procura versão nova nas releases do GitHub, mostra as notas e atualiza |
| 🌍 **4 idiomas** | Português do Brasil e de Portugal, inglês britânico e espanhol; o app abre no idioma escolhido ou do sistema |
| 🌗 **Do seu jeito** | Tema claro ou escuro, tamanho do texto e blocos que se arrastam no PC; no celular, uma gaveta em acordeão com o Resumo em primeiro |

## 📥 Baixar e instalar

Os arquivos ficam na página de **[Releases](https://github.com/giosepeluiz/project-gps-route-planner-app/releases)**. Todos levam `-beta` no nome até a versão 1.0.

| Plataforma | Arquivo | Observação |
|---|---|---|
| 🪟 **Windows (instalável)** | `Routes-Planner-X.Y.Z-beta-windows-setup.exe` | Instalador por usuário, sem pedir administrador. Atualiza sozinho |
| 🪟 **Windows (portátil)** | `Routes-Planner-X.Y.Z-beta-windows-portable.exe` | Um executável só, sem instalar |
| 🐧 **Linux** | `Routes-Planner-X.Y.Z-beta-linux.AppImage` | Dê permissão de execução e abra; sem linha de comando |
| 🍎 **macOS** | `Routes-Planner-X.Y.Z-beta-macos.dmg` | Universal (Apple Silicon e Intel) |
| 🤖 **Android** | `Routes-Planner-X.Y.Z-beta-android.apk` | `arm64-v8a`. Na primeira vez, o Android pede para permitir instalar apps desta fonte |

> [!NOTE]
> O Android só atualiza o app se o APK novo for assinado com a mesma chave do instalado, por isso use sempre os APKs das releases. Os detalhes da atualização estão em [`docs/ATUALIZACAO.md`](docs/ATUALIZACAO.md).

## 🖼️ Telas

A mesma rota de exemplo (Lisboa, quatro paradas) no computador e no celular.

### Computador (Windows)

<p align="center">
<img src="docs/screenshots/01-pc-planejamento-claro.png" width="49%" alt="PC, tema claro: mapa, paradas e Resumo com tempo total, saída, chegada e economia sobre a ordem digitada">
<img src="docs/screenshots/02-pc-planejamento-escuro.png" width="49%" alt="PC, tema escuro: a mesma rota, com os trechos coloridos e as pílulas de tempo e distância">
</p>

### Android

<p align="center">
<img src="docs/screenshots/03-android-resumo-claro.png" width="30%" alt="Android, tema claro: gaveta em acordeão com o Resumo aberto sobre o mapa">
<img src="docs/screenshots/04-android-planejamento-escuro.png" width="30%" alt="Android, tema escuro: botões do mapa à direita e a gaveta de planejamento recolhível">
</p>

## 📖 Como usar

1. **Início e fim.** Digite o ponto de partida (endereço, coordenadas ou link de mapa); o botão de alvo usa o GPS. Desligue **O local de fim é o mesmo do início** para escolher outro fim.
2. **Horário.** **Sair em** ou **Chegar até**, com o horário. Em **Agora**, vale o trânsito ao vivo.
3. **Paradas.** Digite no campo (a partir de 3 letras aparecem sugestões) e toque no **+** para confirmar; ou clique com o botão direito no mapa (toque longo no celular). Dá para escrever uma frase, como *"farmácia perto do Colombo e depois Belém"*: a IA separa os lugares, e a ordem continua sendo do algoritmo.
4. **Resumo.** Tempo total, saída, chegada, distância, economia sobre a ordem digitada e o botão **evitar pedágios**.
5. **Iniciar viagem.** O ícone ▶ ao lado da saída e da chegada começa o acompanhamento por GPS. Antes, um aviso lembra que o planejador **não é um GPS de navegação**: conduza com o seu app preferido.
6. **Salvar (PC).** Ao fechar com uma rota nova, o app pergunta se quer salvá-la como **mesma rota** ou **nova rota**. Na primeira vez há uma tela de consentimento explicando que tudo fica **só neste computador**.

No celular, os blocos ficam numa gaveta embaixo; abrir uma seção recolhe as outras (o **Resumo** vem primeiro). Durante a viagem a gaveta recolhe sozinha e mostra só a próxima parada. A primeira abertura traz um tutorial com balões, que dá para pular e rever em **Configurações → Ajuda**.

## 🔐 Privacidade e segurança

- **Sem conta e sem rastreamento.** Rotas, preferências e a biblioteca ficam **só no seu aparelho**.
- **Nenhuma chave de serviço dentro do app.** Mapas, tempos com trânsito, sugestões, IA e e-mail vêm do **servidor do site** (`rotas.arqueirover.de`), que guarda as chaves. O app só fala com esse endereço fixo, e abrir links externos só aceita `https` e `mailto`.
- O servidor recebe **só as coordenadas** e o tempo em cada parada; os nomes ficam no aparelho. A IA recebe só nomes, a ordem e os minutos, nunca coordenadas.
- As **estatísticas anônimas** só saem com o seu consentimento, sem localização, nomes ou dados pessoais.
- **Biblioteca local:** banco SQLite numa pasta onde o Windows não pede administrador (por padrão, `Documentos/Routes Planner`). Você vê onde fica e pode mudar em **Configurações → Dados**, com botão de procurar. Apagar é reversível até o comando **Otimizar**, que remove de vez e confirma antes.
- **Atualizações** só de servidores do GitHub, com o `sha256` conferido e o tipo do arquivo verificado.
- Backup do Android desligado. A revisão completa está em [`docs/SEGURANCA.md`](docs/SEGURANCA.md).

## 🛠️ Para desenvolvedores

### Arquitetura

| Pasta | O que tem |
|---|---|
| `crates/rotas-core/` | **O motor**, em Rust puro: algoritmo da ordem (Held-Karp até 10 paradas, heurística até 20), tempos, traçado, busca, sessão de viagem, relatórios, biblioteca local (SQLite) e atualizador |
| `app/src-tauri/` | A casca **Tauri 2**: janela, comandos que só validam e repassam, configuração por sistema (`tauri.windows.conf.json`) |
| `app/src-tauri/plugins/trip-service/` | Plugin do Android: serviço em primeiro plano, GPS contínuo, notificações, tela acesa, links compartilhados e instalador de APK |
| `app/src/` | A interface: **React 19**, TypeScript, Tailwind 4 e MapLibre GL 6; só chama o motor por `app/src/lib/engine.ts` |
| `.github/workflows/` | CI (testes do motor e build da interface) e o fluxo de release com os cinco pacotes |
| `docs/` | Plano, paridade com o site, design, ambiente, segurança e atualização |

Regras que valem para todo o código: a ordem das paradas vem do `rotas-core::solver`; **nada de Google** para mapa, rota ou busca; **nenhuma chave no app**; a tela é a do site (veja [`docs/DESIGN.md`](docs/DESIGN.md)).

### Comandos

```powershell
cargo test -p rotas-core
```

```powershell
cd app; npm install; npx tauri icon app-icon.svg; npm run tauri dev
```

> [!IMPORTANT]
> **Não compile dentro do Google Drive.** Edite aqui e espelhe para `C:\dev\rotas-app` com `scripts\sync-local.ps1`. Pré-requisitos (Rust, Android SDK, JDK, WSL2 para o AppImage) e passo a passo em [`docs/AMBIENTE.md`](docs/AMBIENTE.md). Para gerar os pacotes locais em `build/`, use `scripts\build-packages.ps1`.

### Publicar uma versão

Suba a versão (`Cargo.toml`, `app/package.json`, `app/src-tauri/tauri.conf.json`), escreva a seção da versão neste histórico (ela vira as notas da release), faça o commit `Versão X.Y.Z: resumo` e crie a tag `vX.Y.Z`. O fluxo `.github/workflows/release.yml` gera os cinco pacotes e cria a release. O Android exige o keystore nos segredos do repositório. Veja [`docs/ATUALIZACAO.md`](docs/ATUALIZACAO.md).

### Documentos

| | |
|---|---|
| [PLANO.md](docs/PLANO.md) | Arquitetura, chaves, Android, desktop, distribuição e decisões |
| [PARIDADE.md](docs/PARIDADE.md) | Tudo o que o site faz e o destino de cada item no app |
| [DESIGN.md](docs/DESIGN.md) | Layout igual ao site, cores e regras visuais |
| [RECURSOS.md](docs/RECURSOS.md) | Novos recursos sugeridos, por prioridade |
| [PESQUISA-APPS.md](docs/PESQUISA-APPS.md) | O que apps parecidos fazem |
| [AMBIENTE.md](docs/AMBIENTE.md) | O que instalar e como compilar |
| [SEGURANCA.md](docs/SEGURANCA.md) | Revisão de segurança dos apps |
| [ATUALIZACAO.md](docs/ATUALIZACAO.md) | Atualização pelo GitHub e lista de pacotes |

## 📜 Histórico de versões

### 0.4 · modo viagem completo e links da rota

- **Brilho da viagem (0.4.4):** no Android, você escolhe o nível do brilho da tela durante a viagem (20 a 100%, 80% por padrão) em Configurações → Modo viagem.
- **Previsão para o cliente (0.4.3):** o Resumo mostra, em cada parada, "entre HH:MM e HH:MM" (±10 min por padrão, ajustável), em múltiplos de 5.
- **Saída e chegada padrão (0.4.3):** definidas nas Configurações, entram sozinhas numa rota nova e continuam editáveis; as preferências ficam também no banco local.
- **Apelidos no link (0.4.3):** o nome de paradas renomeadas antes da 0.4.2 também vai no link.
- **Apelido da parada no link (0.4.2):** o apelido que você dá a uma parada (duplo clique no nome) vai junto ao copiar ou compartilhar o link, em parâmetros `n<k>=` no fim do endereço, e o app o lê ao abrir o link, no PC e no Android. O site ignora esses parâmetros e abre a mesma rota.
- **Parada concluída (0.4.1):** ao chegar numa parada, o card da viagem troca as informações por um check verde, "Parada concluída" e o nome da parada, por alguns segundos, em vez de o aviso cobrir o card.
- **Seta na rota (0.4.1):** colada na via, a seta segue sempre a direção da rota, mesmo que a bússola ou o GPS discordem; fora da via, pequenas oscilações são ignoradas.
- **Centralizar (0.4.1):** o botão ao lado da bússola ficou só com o ícone.
- **Traço e seta em sincronia:** o pedaço da rota já percorrido some junto com a seta, em tempo real.
- **Alerta ao se afastar de uma parada:** a ~1 km o app pergunta se você já está seguindo; no Android, a pergunta chega como notificação interativa (**Sim, seguindo** / **Ainda não**), mesmo com o app em segundo plano.
- **Câmera como no Waze:** parado por ~8 s, o mapa passa suavemente do 3D para a visão geral 2D da rota restante e volta ao 3D quando o carro anda. Dá para arrastar e girar o mapa à vontade e o botão **Centralizar** aparece ao lado da bússola.
- **Pílulas coloridas nos trechos:** tempo e distância (`21 min · 17.3 km`) sobre o traço, na cor do trecho, com fade ao entrar na navegação.
- **Tela acesa e brilho alto** só durante a viagem, configuráveis na nova seção **Modo viagem**.
- **Links da rota:** `rotas.arqueirover.de`, `routes://` e `rotas://` abrem direto no app (PC e Android); no PC, qualquer link arrastado para a janela é reconhecido, com uma zona desfocada **Solte o link aqui**; no Android, o app aparece no menu **Compartilhar**. O botão **+** abre uma janela para iniciar rota nova ou abrir um link.
- **Traçado pelas ruas em rotas salvas e em "Chegar até"** corrigido (antes só aparecia o traço pontilhado).
- **Estatísticas:** mensagem de agradecimento depois de enviar o relatório anônimo.
- **Pacotes:** lista padrão de cinco arquivos `-beta` (Linux AppImage, Windows instalável e portátil, macOS dmg e Android apk) gerada pelo fluxo de release, e instalador do Windows com a versão certa.

### 0.3 · gestor de rotas em janela e pacotes para todas as plataformas

- **Gestor em janela (PC):** arrastar, redimensionar pelos quatro cantos, fixar e maximizar, com a posição guardada no banco local.
- **Agrupamento e quatro modos de exibição:** por data (padrão), tempo, distância, região, paradas, tipo ou sem grupo; **Miniatura**, **Ícone**, **Lista** e **Detalhes** (tabela com ordenação por coluna).
- **Apelido sugerido ao salvar:** a data por extenso no idioma escolhido, com uma vassoura para limpar.
- **Navegação mais fluida:** ao chegar, o painel já mostra a próxima parada; desvio detectado mais rápido, com intervalo mínimo entre recálculos; seta contínua no Android, sem pulos; cartão da viagem compacto com a gaveta aberta.
- **Ícone do Android** com margem segura nas máscaras redondas e arredondadas.
- **Pacotes:** primeiro conjunto para Windows (instalável e portátil), Linux (AppImage) e Android otimizado (APK de 14.7 MB), mais o suporte a macOS no atualizador.

### 0.2 · teste na rua e biblioteca de rotas

- **GPS confiável (Android):** leitura contínua, uma por segundo; o motor descarta leituras imprecisas e saltos impossíveis, procura o carro perto de onde ele já andou, não o deixa andar para trás e só acusa desvio depois de leituras seguidas.
- **Tempo mais honesto:** sem chave de trânsito, velocidade média que cresce com a distância (cidade ~25 km/h, estrada ~85 km/h); na viagem, o tempo restante acompanha o ritmo real e inclui a permanência nas paradas que faltam.
- **Paradas na viagem:** ao começar, todas ficam travadas; o app nunca reordena sozinho. Concluir, excluir, incluir ou arrastar recalcula só o que falta, a partir de onde o carro está.
- **Celular:** texto maior, faixa de viagem com números grandes, botões do mapa no lugar do menu, gaveta em acordeão com o Resumo primeiro e recolhimento automático em movimento.
- **Digitação:** sugestões de endereço enquanto digita e botão **+** de confirmar; apelido de parada por dois cliques; pausa para descanso com ícone de café.
- **Viagem concluída:** cada mudança de rota vira **aditivo** ao previsto, e o total ajustado é o que se compara com o real; envio das estatísticas por e-mail com consentimento.
- **Notificações (Android):** card fixo e avisos com o app em segundo plano, desligados por padrão.
- **Sem chave do usuário:** a seção de chaves saiu das configurações; tudo vem do servidor do site.
- **Nome e ícone:** o app é o **Routes Planner**, no idioma escolhido, com o ícone do site.
- **Biblioteca de rotas (PC):** banco SQLite local, miniaturas do mapa em JPEG XL, bloco das últimas 10 rotas, gestor com busca, filtros, ordenação, seguir rota e relatório, salvamento ao fechar, tela de consentimento, pasta de dados editável e botão **Otimizar** com confirmação.
- **PC:** barra de título com ícones, ▶ ao lado da saída e da chegada, engrenagem de configurações, interruptor de **evitar pedágios** e mais dados no Resumo.
- **Atualização pelo GitHub:** busca ao abrir (dá para desligar) e em **Configurações → Atualizações**, com notas e instalação direta.
- **Segurança:** revisão completa em [`docs/SEGURANCA.md`](docs/SEGURANCA.md).

### 0.1 · preparação

Motor em Rust com o algoritmo da ordem portado do site (Held-Karp até 10 paradas, heurística até 20, travas e "Chegar até"), casca Tauri 2 com a janela do Windows sem a barra do sistema, interface do site com mapa MapLibre (vira globo ao afastar), os quatro idiomas, mapa e viagem, relatórios em PDF e o primeiro build de Android.

## 🤝 Licença e créditos

[MIT](LICENSE), como o site.

Desenvolvido por **Giosepe Luiz dos Santos**, com a colaboração do **Anthropic Claude Fable 5.2** e **Opus 5.5** e do **Google Gemini 4 Carbon**.
