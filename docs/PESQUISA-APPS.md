# Apps parecidos: o que vale levar para o Routes Planner

Pesquisa feita em novembro de 2026 sobre planejadores de rota com várias paradas. As fontes são
blogs e páginas dos próprios fornecedores (com interesse comercial), então isto é **ideia de
produto**, não comparação técnica. O que cada app faz de interessante, e o que cabe aqui:

## O que os outros fazem

| App | O que chama atenção |
|---|---|
| [Circuit / Spoke](https://getcircuit.com/route-planner/blog/route-optimizer-app) | Adicionar paradas de vários jeitos: contatos do telefone, **foto de um endereço** (câmera), colar texto e **importar arquivo**. Simples para quem nunca usou. |
| [Route4Me](https://support.route4me.com/faq/best-free-route-planner-apps/) | **Modo offline**: o motorista segue e conclui paradas sem internet. Pensado para frotas, é caro. |
| [OptimoRoute](https://www.routific.com/blog/multi-stop-route-planners) | **Janelas de horário** por parada, prioridades e tipos de veículo. |
| MyWay (citado em [guias](https://www.routific.com/blog/best-route-planner-app-android)) | Editar a rota **segurando e arrastando** uma parada; limite grátis de 15 paradas. |
| [Routific, Locus e afins](https://www.routific.com/blog/apps-for-delivery-routes) | Planilha → rota, ETA para o cliente, prova de entrega, painel de desempenho. |

Nenhuma das fontes detalha a "biblioteca" de rotas salvas; o que há de comum é **repetir rotas**
(rotas recorrentes, duplicar, modelos), que é o que o gestor de rotas passa a permitir.

## O que já temos (e o gestor reforça)

- Ordem ótima exata até 10 paradas, **travas**, "chegar até" com horário, pausas para descanso.
- Tempos com trânsito (Google/TomTom, pelo servidor), traçado pelas ruas, IA só comentando.
- Relatório em PDF, compartilhar por link, viagem pelo GPS com recálculo.
- **Novo no computador:** rotas salvas num banco local (com apelido, favorita, busca, filtros, lixeira),
  mapas em JPEG XL na pasta `saved_maps` e relatórios gerados sem nenhuma consulta.

## Ideias para as próximas versões (por valor × esforço)

1. **Duplicar rota salva e "rota de hoje"**: abrir uma rota do gestor como modelo (trocando só o
   horário) e fixar uma como padrão do dia. Baixo esforço; usa o que o banco já guarda.
2. **Importar paradas de planilha/CSV e de texto colado** (uma lista de endereços de uma vez), com a
   confirmação de cada endereço antes de entrar. Muito pedido em apps de entrega.
3. **Janelas de horário por parada** ("entre 9h e 11h"), além do "chegar até": o motor já tem o
   horário de chegada; falta o intervalo.
4. **Notas e foto por parada** ("portão azul, tocar duas vezes"), guardadas na rota salva e no relatório.
5. **Etiquetas/pastas no gestor** (Clientes, Mercado, Viagem) e filtro por etiqueta.
6. **Modo offline**: mapa em cache e tempos da rota salva (já no banco) para seguir sem internet.
7. **Estimativa de chegada para quem espera**: enviar um link com o horário previsto e a posição
   (precisa de servidor; combina com a ponte do site).
8. **Resumo semanal** no gestor: rotas feitas, quilômetros e tempo parado, a partir das viagens
   concluídas (as estatísticas da viagem já existem; falta guardá-las na biblioteca).
9. **Exportar/importar a biblioteca** (um arquivo `.zip` com banco e mapas) para trocar de computador.
10. **Atalhos de teclado** no gestor (buscar, abrir, seguir, excluir) e arrastar para reordenar favoritas.

## Decisões de design desta rodada

- Tudo do gestor lê **só do banco local**: nenhuma API é chamada para listar, buscar, abrir ou gerar
  relatório. Os serviços só entram quando a pessoa pede para **seguir** a rota.
- O retrato salvo guarda todos os números, o traçado pelas ruas, o texto da IA e a imagem do mapa.
- Excluir não apaga: marca `enabled = 0` (lixeira, com restaurar). **Otimizar** apaga de vez,
  com confirmação.
- Mapas em **JPEG XL** (sem perdas, Rust puro, MIT), reduzidos à largura do relatório (1100 px) e com
  as cores em 32 níveis: cerca de 100 a 170 KB por rota. Codificadores com perdas (`jxl-encoder`,
  `jpegxl-rs`) têm licença AGPL/GPL, e o `libjxl` exige compilar C++ com CMake; por isso não entraram.
  Se o tamanho incomodar, o caminho é trocar o codificador mantendo o mesmo formato de arquivo.
