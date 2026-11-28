# Novos recursos sugeridos

Recursos que os apps permitem (ou que ficam melhores num app) além do que o site
já faz. Prioridade: **A** alta, **M** média, **B** baixa. "Onde": PC = Windows
e Linux.

## Que só um app permite

| P | Recurso | Onde | O que faz |
|---|---|---|---|
| A | **Viagem com a tela apagada** | Android | GPS no bolso; notificação fixa com a próxima parada, a chegada prevista e os botões *Pausar* e *Cheguei*. |
| A | **Rotas salvas e histórico** | todos | Rotas com nome (as do dia a dia) e as viagens passadas com estatísticas e PDFs, num banco local (SQLite). |
| A | **Funciona sem sinal** | todos | Abre a última rota, os horários e o mapa já visto sem internet; recalcula com estimativa e avisa. |
| M | **Mapa offline da região** | todos | Baixa a área da rota (PMTiles do OpenStreetMap, servidos pelo motor) para ver o mapa sem sinal. |
| M | **Widget e atalhos** | Android | Widget com a próxima parada; atalhos "Nova rota" e "Continuar viagem" no ícone. |
| M | **Jump List e bandeja** | Windows | "Nova rota" e as rotas salvas no ícone da barra de tarefas; ícone na bandeja durante a viagem. |
| M | **Arrastar arquivos** | PC | Soltar CSV, GPX ou KML no globo vira paradas; exportar a rota em GPX e KML. |
| B | **Android Auto** | Android | A próxima parada na tela do carro (aprovação específica da Google; por último). |

## Mapa (inspirados no Google Earth, sem mudar a tela do site)

Todos entram como um botão ou uma opção dentro do layout do site. Nenhum muda
a posição dos blocos nem cria telas novas.

| P | Recurso | O que faz |
|---|---|---|
| A | **Camadas** | Mapa (padrão, o do site), satélite e relevo 3D, num botão novo junto do zoom. |
| M | **Sobrevoo da rota** | Botão no bloco Resumo: a câmera percorre o caminho em 3D antes de sair. Bom para conhecer um lugar novo. |
| M | **Perfil de altitude** | No toque num trecho (onde o site já mostra distância e tempo): subidas e descidas daquele trecho. |
| B | **Prédios 3D e luz do dia** | Opção nas Configurações: luz do sol conforme a hora da chegada. |

## Planejamento

| P | Recurso | Onde | O que faz |
|---|---|---|---|
| A | **Importar paradas de planilha** | todos | Colar ou abrir CSV/Excel com endereços (e janelas de horário) e virar paradas de uma vez, com a lista dos que não foram achados. |
| A | **Janela de horário por parada** | todos | "Entre 9h e 11h": o algoritmo respeita (Held-Karp com janelas até 10; heurística depois) e avisa quando não dá. |
| M | **Custo da viagem** | todos | Combustível ou energia (consumo do carro + preço) e portagens/pedágios estimados no Resumo e no PDF. |
| M | **Perfil do veículo** | todos | Carro, moto, van, elétrico (autonomia e paradas de recarga); a TomTom aceita o perfil na matriz. |
| M | **Favoritos e contatos por parada** | todos | Lugares frequentes com um toque; telefone e observação na parada, com botão de ligar ou mandar mensagem ao chegar. |
| M | **Tempo no caminho** | todos | Previsão do tempo (chuva, neve) na hora em que se passa em cada trecho (Open-Meteo, gratuito, sem chave). |
| B | **Várias rotas no mesmo dia** | todos | Dividir 30 paradas em 2 dias ou entre 2 carros. |

## Viagem

| P | Recurso | Onde | O que faz |
|---|---|---|---|
| A | **Avisos por voz** | todos | "Chegando em Belém em 500 metros", "Parada concluída", "Rota recalculada", pela voz do sistema, sem serviço externo. |
| M | **Compartilhar a viagem ao vivo** | todos | Link temporário que mostra onde o carro está e a chegada prevista (precisa de um serviço pequeno no site). |
| M | **Avisar quem espera** | Android | Mensagem pronta ("Chego às 10:15") pelo app escolhido, quando sai para a parada. |
| B | **Comprovante de entrega** | Android | Foto e assinatura na parada, que entram no relatório final. |
| B | **Mapa noturno automático** | todos | Mapa escuro ao anoitecer durante a viagem. |

## Ordem sugerida para depois da paridade

1. Rotas salvas e histórico + funciona sem sinal (base para o resto).
2. Viagem com a tela apagada + avisos por voz (o que mais muda o uso na rua).
3. Camadas (satélite e relevo) e sobrevoo da rota.
4. Importar planilha + janela de horário (para quem faz entregas e visitas).
5. Custo da viagem + perfil do veículo.
6. O resto, conforme o uso.
