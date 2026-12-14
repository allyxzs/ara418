//! Linha de comando do ARA 418 — Sino.
//!
//! Comandos: `demo`, `scan <arquivo> [referência]`, `serve`,
//! `grafico [arquivo]` e `help`. Sem argumentos, mostra a demonstração.

use ara418::exemplo::{exemplo, referencia_exemplo, texto_demo};
use ara418::grafico::grafico_svg;
use ara418::nucleo::{auditar, inteiro_pt, relatorio, Momento};
use std::process::ExitCode;

const AJUDA: &str = "\
ARA 418 — Sino · Cada badalada na hora certa

Auditor local de cron/agendamentos, em Rust só com a biblioteca padrão:
nenhuma crate externa, nenhuma rede. A interface web escuta apenas em
127.0.0.1:4180. O Sino nunca instala, edita ou executa tarefas — só lê
o texto do crontab e faz as contas.

Uso: bin/ara418 <comando> [argumentos]

Comandos:
  demo                                demonstração com o crontab fictício
                                      embutido (referência fixa
                                      2026-01-05T00:00, saída determinística)
  scan <arquivo> [AAAA-MM-DDTHH:MM]   audita um arquivo de crontab a
                                      partir da referência (padrão: a
                                      referência fixa da demonstração)
  serve                               torre do sino em http://127.0.0.1:4180
  grafico [arquivo]                   gera o gráfico SVG de tarefas por
                                      hora (padrão: assets/grafico.svg)
  help                                esta ajuda

Formato lido: crontab de usuário (5 campos + comando), apelidos
@daily/@weekly/@monthly/@yearly/@hourly/@reboot, comentários, linhas
de ambiente (SHELL=, PATH=, TZ=). Horários são de parede, sem fuso.
";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let comando = args.first().map(|s| s.as_str()).unwrap_or("demo");
    let resultado = executar(comando, &args[1.min(args.len())..]);
    match resultado {
        Ok(()) => ExitCode::SUCCESS,
        Err(mensagem) => {
            eprintln!("erro: {}", mensagem);
            ExitCode::FAILURE
        }
    }
}

fn executar(comando: &str, args: &[String]) -> Result<(), String> {
    match comando {
        "demo" => {
            print!("{}", texto_demo());
            Ok(())
        }
        "help" | "--help" | "-h" | "ajuda" => {
            print!("{}", AJUDA);
            Ok(())
        }
        "scan" => {
            let arquivo = args
                .first()
                .ok_or_else(|| "uso: bin/ara418 scan <arquivo> [AAAA-MM-DDTHH:MM]".to_string())?;
            let referencia = match args.get(1) {
                Some(texto) => Momento::analisar(texto)?,
                None => referencia_exemplo(),
            };
            let texto = std::fs::read_to_string(arquivo)
                .map_err(|e| format!("não consegui ler {}: {}", arquivo, e))?;
            let auditoria = auditar(&texto, &referencia);
            print!(
                "{}",
                relatorio(&auditoria, &format!("Auditoria de {}.", arquivo))
            );
            Ok(())
        }
        "serve" => ara418::web::servir(),
        "grafico" => {
            let destino = args.first().map(|s| s.as_str()).unwrap_or("assets/grafico.svg");
            let svg = grafico_svg(&exemplo());
            std::fs::write(destino, &svg)
                .map_err(|e| format!("não consegui gravar {}: {}", destino, e))?;
            println!(
                "Gráfico gravado em {} ({} bytes).",
                destino,
                inteiro_pt(svg.len() as u64)
            );
            Ok(())
        }
        outro => Err(format!("comando desconhecido: {}\n\n{}", outro, AJUDA)),
    }
}
