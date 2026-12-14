//! Exemplo embutido determinístico: um crontab fictício com os problemas
//! clássicos plantados de propósito e data de referência fixa.

use crate::nucleo::{auditar, relatorio, Auditoria, Momento};

/// Referência fixa da demonstração: segunda-feira, 5 de janeiro de 2026,
/// meia-noite. Todas as saídas do exemplo derivam daqui.
pub fn referencia_exemplo() -> Momento {
    Momento::novo(2026, 1, 5, 0, 0).expect("data fixa válida")
}

/// Crontab fictício. Problemas plantados:
/// - três tarefas às 02:00 (colisão diária; em dias úteis, três juntas);
/// - limpeza e `@daily` sem comentário/dono;
/// - 30 de fevereiro (horário impossível);
/// - minuto 99 e hora 25 (campos inválidos);
/// - 29 de fevereiro (só em ano bissexto);
/// - `%` sem escape no comando do carimbo;
/// - cinco tarefas no minuto 0 (concentração na virada da hora).
/// O healthcheck em 7/22/37/52 é o exemplo de minuto bem espalhado.
pub const CRONTAB_EXEMPLO: &str = "\
# Crontab de exemplo do ARA 418 — Sino (fictício, só para auditoria)
SHELL=/bin/sh
PATH=/usr/local/bin:/usr/bin:/bin

# dono: backup — cópia noturna completa
0 2 * * * /usr/bin/backup --completo
# dono: relatorios — resumo dos dias úteis
0 2 * * 1-5 /usr/bin/relatorio-diario
0 2 * * * /opt/limpeza.sh
# dono: infra — healthcheck com minutos espalhados de propósito
7,22,37,52 * * * * /usr/bin/healthcheck
# dono: arquivo — fechamento anual (data plantada errada)
30 3 30 2 * /usr/bin/fechamento-anual
# dono: ninguem — linha quebrada de propósito
99 25 * * * /usr/bin/quebrado
# dono: calendario — aniversário bissexto
0 0 29 2 * /usr/bin/bissexto
@daily /usr/bin/diario
# dono: semanal — faxina de domingo à noite
45 23 * * 0 /usr/bin/faxina-semanal
# dono: carimbo — percentual sem escape de propósito
10 4 * * * /bin/echo carimbo-%Y-%m-%d
";

pub fn exemplo() -> Auditoria {
    auditar(CRONTAB_EXEMPLO, &referencia_exemplo())
}

pub fn texto_demo() -> String {
    let auditoria = exemplo();
    let mut s = relatorio(
        &auditoria,
        "Demonstração com o crontab fictício embutido (problemas plantados de propósito).",
    );
    s.push_str(
        "\nPara auditar um arquivo seu: bin/ara418 scan <arquivo> [AAAA-MM-DDTHH:MM]\n\
         Para a torre com mostrador de 24h: bin/ara418 serve  →  http://127.0.0.1:4180\n",
    );
    s
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn valores_ancora_do_exemplo() {
        let a = exemplo();
        assert_eq!(a.tarefas.len(), 10);
        assert_eq!(a.validas(), 8);
        assert_eq!(a.invalidas(), 1);
        assert_eq!(a.impossiveis(), 1);
        assert_eq!(a.sem_comentario(), 2);
        assert_eq!(a.no_minuto_zero(), 5);
        // Colisão diária às 02:00 durante os 7 dias da janela.
        assert_eq!(a.colisoes.len(), 7);
        assert_eq!(a.colisoes[0].quando.texto(), "2026-01-05 02:00");
        assert_eq!(a.colisoes[0].linhas, vec![6, 8, 9]);
        // Próximas execuções conhecidas.
        assert_eq!(a.tarefas[0].proximas[0].texto(), "2026-01-05 02:00");
        assert_eq!(a.tarefas[3].proximas[0].texto(), "2026-01-05 00:07");
        assert_eq!(a.tarefas[6].proximas[0].texto(), "2028-02-29 00:00");
        assert_eq!(a.tarefas[8].proximas[0].texto(), "2026-01-11 23:45");
        // Eventos em 7 dias: backup 7 + relatório 5 + limpeza 7 +
        // healthcheck 4×24×7=672 + diário 7 + faxina 1 + carimbo 7 = 706.
        assert_eq!(a.total_eventos_7d, 706);
    }
}
