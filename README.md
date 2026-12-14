# ARA 418 — Sino

![Logo do ARA 418 — Sino](assets/logo.svg)

**Cada badalada na hora certa**

![Demonstração do ARA 418 — Sino: a torre, o sino que balança e a placa de achados](assets/demo.gif)

Auditor local de cron/agendamentos em Rust, sem crates externas. O Sino lê
o texto de um crontab, expande as próximas execuções de cada tarefa e
aponta os problemas clássicos de agendamento — **sem nunca instalar,
editar ou executar tarefa alguma**. É leitura e conta, 100% na sua
máquina: a interface web escuta só em `127.0.0.1:4180`.

## O que ele audita

- **Próximas execuções** de cada tarefa a partir de uma data de
  referência (inclusive), com busca de até 8 anos — cobre 29 de
  fevereiro com folga.
- **Colisões**: minutos em que duas ou mais tarefas disparam juntas,
  enumerados nos 7 dias seguintes à referência.
- **Horários impossíveis**: 30 de fevereiro, 31 de abril e afins nunca
  ocorrem (mas 29 de fevereiro é só bissexto, e a regra do OU abaixo
  pode "salvar" uma data).
- **Campos inválidos**: minuto 99, hora 25, passo zero, intervalo
  invertido, nome de mês/dia desconhecido, apelido `@...` errado,
  linha incompleta ou sem comando.
- **Tarefas sem comentário/dono**: linha sem comentário imediatamente
  acima é sinalizada — ninguém sabe de quem é nem por quê.
- **Concentração na virada da hora**: quantas tarefas disparam no
  minuto 0; com 3 ou mais e pelo menos 40% das agendadas, vem o aviso
  para espalhar os minutos (7, 22, 37, 52…).
- **Fuso e horário de verão (DST)**: o arquivo declara `TZ=`? Tarefas
  entre 00:00 e 03:59 caem na janela em que, na virada do DST onde ele
  existe, o horário pode não existir ou se repetir — o cron pode pular
  ou duplicar a tarefa. Os horários auditados são **de parede**, sem
  conversão de fuso, como o cron os vê no relógio local.
- Extras: regra do OU entre dia do mês e dia da semana (ambos
  restritos → basta um casar), `%` sem escape no comando (vira quebra
  de linha + entrada no cron), comando sem caminho absoluto (depende
  do PATH enxuto do cron), duplicatas exatas, frequência alta (a cada
  5 minutos ou menos) e `@reboot` sem horário.

Formato lido: crontab de usuário (5 campos + comando), com `*`, `*/n`,
`a-b`, `a-b/n`, `a/n`, listas, nomes `JAN`–`DEC` e `SUN`–`SAT`
(0 e 7 = domingo), apelidos `@yearly`, `@annually`, `@monthly`,
`@weekly`, `@daily`, `@midnight`, `@hourly`, `@reboot`, comentários e
linhas de ambiente (`SHELL=`, `PATH=`, `TZ=`).

## A torre

A interface é um objeto único: uma **torre de sino / relógio de
estação** de pedra. No alto, a sineira com o sino de bronze balançando
(animação CSS) e cordas descendo pelas laterais até os nós de madeira.
No corpo da torre, um **mostrador analógico de 24 horas** desenhado em
SVG — 0 no topo, sentido horário — com os ponteiros da referência, o
setor bronze da madrugada (janela DST) e um ponto colorido para cada
horário de tarefa. À esquerda, o **livro de registro** do sineiro
recebe o crontab colado; à direita, a **placa de pedra** grava o
resumo, os achados e as próximas badaladas. Fontes do sistema, sem CDN.

![Print da torre do Sino com o exemplo embutido](assets/print.png)

## Como rodar

Pré-requisito: Rust estável (`cargo`). Nenhuma crate é baixada.

```sh
bin/ara418 demo                                  # demonstração determinística
bin/ara418 scan meu.crontab                      # audita um arquivo
bin/ara418 scan meu.crontab 2026-06-01T00:00     # …a partir de outra referência
bin/ara418 serve                                 # torre em http://127.0.0.1:4180
bin/ara418 grafico                               # regenera assets/grafico.svg
bin/ara418 help
```

Ou via Makefile: `make test`, `make demo`, `make serve`, `make check`.

Para auditar o seu crontab de verdade: `crontab -l > meu.crontab` e
depois `bin/ara418 scan meu.crontab` — o Sino lê o arquivo que você
apontar, e só ele.

## API JSON (127.0.0.1:4180)

| Rota | Método | O que faz |
| --- | --- | --- |
| `/` | GET | a torre do sino |
| `/api/saude` | GET | `{"ok":true,...}` |
| `/api/exemplo` | GET | auditoria do crontab fictício embutido |
| `/api/auditar` | POST | corpo `{"texto":"<crontab>","referencia":"AAAA-MM-DDTHH:MM"}` (referência opcional) |

Status: 200 sucesso, 400 entrada inválida, 404 rota desconhecida,
405 método não permitido. A API recebe texto e devolve a auditoria —
não lê arquivos do disco nem executa comandos.

## Exemplo embutido e valores-âncora

A demonstração usa um crontab fictício com os problemas plantados de
propósito e referência fixa **2026-01-05T00:00** (segunda-feira).
Valores conferidos nos testes:

- 10 tarefas: **8 agendadas, 1 inválida** (`99 25 * * *`),
  **1 impossível** (`30 3 30 2 *` — 30 de fevereiro),
  **2 sem comentário/dono** (a limpeza das 02:00 e o `@daily`).
- **706 eventos** nos 7 dias seguintes e **7 minutos com colisão** —
  todo dia às **02:00**; em dias úteis são 3 tarefas juntas
  (linhas 6, 8 e 9), no fim de semana, 2.
- **5 das 8** tarefas agendadas disparam no minuto 0 — concentração na
  virada da hora. O healthcheck em `7,22,37,52` é o contraexemplo bem
  espalhado: próxima badalada 2026-01-05 00:07, 672× em 7 dias.
- O bissexto (`0 0 29 2 *`) só dispara em **2028-02-29 00:00**.
- A faxina de domingo (`45 23 * * 0`) cai em **2026-01-11 23:45**.
- Achados do exemplo: **2 erros, 5 avisos, 3 infos** (incluindo o `%`
  sem escape, a janela DST da madrugada e o fuso não declarado).
- Pico do gráfico: **4 tarefas distintas tocam as 02h** (backup,
  relatório, limpeza e healthcheck).

![Gráfico de tarefas por hora do dia, gerado pelo código](assets/grafico.svg)

## Privacidade

- 100% local: sem rede, sem telemetria, sem crates externas — só a
  biblioteca padrão do Rust.
- O servidor escuta apenas em `127.0.0.1:4180`.
- O Sino nunca instala, edita ou executa tarefas; `scan` lê somente o
  arquivo que você indicar e a API só recebe o texto que você colar.
- Nada é gravado em disco, exceto o `grafico.svg` quando você pede.

## Limitações

- Formato de **crontab de usuário** (5 campos + comando). O formato de
  sistema (`/etc/crontab`, com campo de usuário extra) não é lido —
  remova a coluna do usuário antes de auditar.
- Horários **de parede, sem fuso**: não há conversão entre fusos nem
  tabela de transições DST; os avisos de fuso/DST são documentados,
  não calculados por zona. `TZ=`/`CRON_TZ=` são detectados e relatados.
- A referência padrão de `scan` é a fixa da demonstração
  (2026-01-05T00:00); passe a sua para auditar "a partir de agora".
- A janela de colisões é de 7 dias e limitada a 250 mil eventos
  (tarefas a cada minuto em quantidade estouram a enumeração; o
  truncamento é avisado).
- Sintaxes estendidas de outros agendadores (segundos, `L`, `W`, `#`
  do Quartz, systemd timers) não são suportadas — aparecem como campo
  inválido, que é o comportamento certo para um crontab clássico.

## Testes

```sh
cargo test
```

17 testes: calendário civil, expansão de campos e nomes, campos
inválidos, horário impossível × bissexto × regra do OU, colisões,
valores-âncora do exemplo, API (200/400/404/405) e o
`assets/grafico.svg` conferido byte a byte contra o gerado pelo código.
O CI (ubuntu-24.04, Rust estável) roda os testes, a demo e a conferência
do gráfico.

## Licença

MIT © 2026 allyxzs. Veja [LICENSE](LICENSE).
