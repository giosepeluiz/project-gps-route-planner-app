# Segurança dos apps (Windows, Linux e Android)

Revisão feita na versão 0.2.0. Resume o que foi conferido, o que foi corrigido e o que ainda é
decisão ou trabalho futuro.

## As APIs e as chaves estão ocultas?

**Sim: nenhuma chave de serviço vai dentro do app.** Conferido assim:

- Busca por padrões de chave (`AIza…`, `gsk_…`, `sk-…`, `api_key=…`, `Bearer …`) em todo o
  repositório e em todo o conteúdo do APK (bibliotecas nativas, `classes*.dex`, `assets`): nada.
- Os binários só trazem os **endereços** públicos dos serviços (TomTom, OpenRouteService, Gemini,
  Groq, Nominatim, OpenFreeMap, o site), nunca chaves.
- As chaves só existem no **servidor do site** (variáveis de ambiente da Vercel). O app **não pede chave ao usuário** (a seção "Chaves de serviço" das Configurações foi removida na 0.2.0). Só o desenvolvedor, no próprio computador, pode usar variáveis de ambiente ou o `dev.env` (só em build de depuração).
- As chamadas de rede saem todas do **Rust** (`rotas-core`), nunca do JavaScript da interface.
  A política de conteúdo (CSP) da janela só deixa a interface falar com o próprio app (`ipc:`) e
  com o servidor de tiles do mapa (`tiles.openfreemap.org`). Uma injeção de script não consegue
  mandar dados para fora nem chamar uma API por conta própria.
- O que o app pede ao site (`rotas.arqueirover.de`) é fixo no código (nunca vem de link, rota ou
  configuração): `GET /api/suggest`, `GET /api/status`, `POST /api/plan`, `POST /api/ai/review`, `POST /api/ai/parse` e `POST /api/trip-report`. São rotas
  públicas do site, limitadas por IP e sem segredo; as chaves (TomTom, Google, IA, e-mail) ficam
  só lá. O app limita o tempo (8 s) e o tamanho da resposta (256 KB) e valida o que volta.

## O que foi corrigido nesta revisão

| Achado | Correção |
|---|---|
| Android: o backup automático guardaria as rotas e as configurações | `android:allowBackup="false"` e `fullBackupContent="false"` no manifesto |
| Abrir link: a permissão `opener:allow-open-url` valia para qualquer endereço | Agora só `https://*` e `mailto:*` (`capabilities/default.json`) |
| Notificações: texto vindo da rota podia ter quebras de linha ou ser enorme | O plugin limpa (sem caracteres de controle) e corta o texto (80 e 200 caracteres) |
| Envio de estatísticas: e-mail ou corpo inválido seguiam para o servidor | O Rust confere o formato do e-mail e o tamanho (16 000 bytes, o mesmo limite do servidor) antes de enviar |

## Conferido e sem problema

- **Comandos expostos à interface**: só validam e repassam; nenhum dá acesso a arquivos, shell ou
  rede arbitrária. `save_report` limpa o nome do arquivo (`safe_file_name`) e grava só na pasta
  Documentos/Routes Planner.
- **Links de mapa colados** (`resolve`): só hosts de mapas conhecidos, por HTTPS, com validação
  (proteção contra SSRF).
- **Links de rota** (`https://rotas.arqueirover.de/r/…` e `rotas://r/…`): lidos pelo motor, que
  valida cada campo; nenhum endereço vira navegação.
- **Tráfego em texto puro**: `usesCleartextTraffic` é `false` em release (só o build de teste
  permite).
- **Estatísticas anônimas**: só com o consentimento da pessoa, mostrando o que será enviado;
  números da viagem e dados técnicos do aparelho, sem localização, nomes de lugares nem texto
  livre. O servidor valida de novo.
- **Rota guardada no aparelho**: sai do armazenamento quando a viagem termina.

## Atenção: o APK de teste não é o de distribuição

O APK que vem sendo enviado para teste é de **depuração**:

- o WebView aceita depuração remota (qualquer um com o aparelho desbloqueado e cabo vê o que a
  interface chama);
- usa o servidor OSRM de demonstração para o traçado quando não há chave (só em desenvolvimento);
- não é assinado nem ofuscado.

Para distribuir: build **release** (sem depuração, sem OSRM demo, com otimização), assinado com
chave própria guardada fora do repositório (`*.keystore` e `keystore.properties` já estão no
`.gitignore`).

## Pendências de segurança

1. Assinatura do APK/MSI e verificação dos links de app (`assetlinks.json`).
2. Autenticação leve nas rotas `/api` do site (ex.: chave por instalação) para limitar o uso fora
   do app; hoje elas são públicas e limitadas por IP.
