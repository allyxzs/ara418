//! JSON mínimo (ler e escrever) só com a biblioteca padrão.

#[derive(Debug, Clone, PartialEq)]
pub enum Valor {
    Nulo,
    Bool(bool),
    Numero(f64),
    Texto(String),
    Lista(Vec<Valor>),
    Objeto(Vec<(String, Valor)>),
}

impl Valor {
    pub fn texto(s: impl Into<String>) -> Valor {
        Valor::Texto(s.into())
    }
    pub fn inteiro(n: i64) -> Valor {
        Valor::Numero(n as f64)
    }
    pub fn objeto(campos: Vec<(&str, Valor)>) -> Valor {
        Valor::Objeto(
            campos
                .into_iter()
                .map(|(k, v)| (k.to_string(), v))
                .collect(),
        )
    }
    pub fn campo(&self, nome: &str) -> Option<&Valor> {
        match self {
            Valor::Objeto(campos) => campos.iter().find(|(k, _)| k == nome).map(|(_, v)| v),
            _ => None,
        }
    }
    pub fn como_texto(&self) -> Option<&str> {
        match self {
            Valor::Texto(s) => Some(s),
            _ => None,
        }
    }
    pub fn para_texto(&self) -> String {
        let mut s = String::new();
        self.escrever(&mut s);
        s
    }
    fn escrever(&self, s: &mut String) {
        match self {
            Valor::Nulo => s.push_str("null"),
            Valor::Bool(b) => s.push_str(if *b { "true" } else { "false" }),
            Valor::Numero(n) => {
                if n.fract() == 0.0 && n.abs() < 9.0e15 {
                    s.push_str(&format!("{}", *n as i64));
                } else {
                    s.push_str(&format!("{}", n));
                }
            }
            Valor::Texto(t) => escapar(t, s),
            Valor::Lista(itens) => {
                s.push('[');
                for (i, item) in itens.iter().enumerate() {
                    if i > 0 {
                        s.push(',');
                    }
                    item.escrever(s);
                }
                s.push(']');
            }
            Valor::Objeto(campos) => {
                s.push('{');
                for (i, (k, v)) in campos.iter().enumerate() {
                    if i > 0 {
                        s.push(',');
                    }
                    escapar(k, s);
                    s.push(':');
                    v.escrever(s);
                }
                s.push('}');
            }
        }
    }
}

fn escapar(texto: &str, s: &mut String) {
    s.push('"');
    for c in texto.chars() {
        match c {
            '"' => s.push_str("\\\""),
            '\\' => s.push_str("\\\\"),
            '\n' => s.push_str("\\n"),
            '\r' => s.push_str("\\r"),
            '\t' => s.push_str("\\t"),
            c if (c as u32) < 0x20 => s.push_str(&format!("\\u{:04x}", c as u32)),
            c => s.push(c),
        }
    }
    s.push('"');
}

struct Leitor<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Leitor<'a> {
    fn espacos(&mut self) {
        while self.pos < self.bytes.len() && self.bytes[self.pos].is_ascii_whitespace() {
            self.pos += 1;
        }
    }
    fn espiar(&mut self) -> Result<u8, String> {
        self.espacos();
        self.bytes
            .get(self.pos)
            .copied()
            .ok_or_else(|| "JSON truncado".to_string())
    }
    fn esperar(&mut self, b: u8) -> Result<(), String> {
        if self.espiar()? == b {
            self.pos += 1;
            Ok(())
        } else {
            Err(format!("JSON inválido na posição {}", self.pos))
        }
    }
    fn literal(&mut self, palavra: &str, valor: Valor) -> Result<Valor, String> {
        if self.bytes[self.pos..].starts_with(palavra.as_bytes()) {
            self.pos += palavra.len();
            Ok(valor)
        } else {
            Err(format!("JSON inválido na posição {}", self.pos))
        }
    }
    fn texto(&mut self) -> Result<String, String> {
        self.esperar(b'"')?;
        let mut saida = String::new();
        loop {
            let b = *self
                .bytes
                .get(self.pos)
                .ok_or_else(|| "JSON truncado em texto".to_string())?;
            self.pos += 1;
            match b {
                b'"' => return Ok(saida),
                b'\\' => {
                    let e = *self
                        .bytes
                        .get(self.pos)
                        .ok_or_else(|| "JSON truncado em escape".to_string())?;
                    self.pos += 1;
                    match e {
                        b'"' => saida.push('"'),
                        b'\\' => saida.push('\\'),
                        b'/' => saida.push('/'),
                        b'n' => saida.push('\n'),
                        b'r' => saida.push('\r'),
                        b't' => saida.push('\t'),
                        b'b' => saida.push('\u{0008}'),
                        b'f' => saida.push('\u{000c}'),
                        b'u' => {
                            let hex = |leitor: &mut Leitor| -> Result<u32, String> {
                                if leitor.pos + 4 > leitor.bytes.len() {
                                    return Err("escape \\u truncado".to_string());
                                }
                                let s = std::str::from_utf8(
                                    &leitor.bytes[leitor.pos..leitor.pos + 4],
                                )
                                .map_err(|_| "escape \\u inválido".to_string())?;
                                leitor.pos += 4;
                                u32::from_str_radix(s, 16)
                                    .map_err(|_| "escape \\u inválido".to_string())
                            };
                            let mut codigo = hex(self)?;
                            if (0xD800..0xDC00).contains(&codigo)
                                && self.bytes[self.pos..].starts_with(b"\\u")
                            {
                                self.pos += 2;
                                let baixo = hex(self)?;
                                codigo = 0x10000
                                    + ((codigo - 0xD800) << 10)
                                    + baixo.saturating_sub(0xDC00);
                            }
                            saida.push(
                                char::from_u32(codigo)
                                    .ok_or_else(|| "escape \\u inválido".to_string())?,
                            );
                        }
                        _ => return Err("escape JSON inválido".to_string()),
                    }
                }
                _ => {
                    // Reconstrói o caractere UTF-8 a partir do primeiro byte.
                    let inicio = self.pos - 1;
                    let largura = if b < 0x80 {
                        1
                    } else if b >= 0xF0 {
                        4
                    } else if b >= 0xE0 {
                        3
                    } else {
                        2
                    };
                    let fim = (inicio + largura).min(self.bytes.len());
                    let trecho = std::str::from_utf8(&self.bytes[inicio..fim])
                        .map_err(|_| "UTF-8 inválido no JSON".to_string())?;
                    saida.push_str(trecho);
                    self.pos = fim;
                }
            }
        }
    }
    fn numero(&mut self) -> Result<Valor, String> {
        let inicio = self.pos;
        while self.pos < self.bytes.len()
            && matches!(self.bytes[self.pos], b'-' | b'+' | b'.' | b'e' | b'E' | b'0'..=b'9')
        {
            self.pos += 1;
        }
        let trecho = std::str::from_utf8(&self.bytes[inicio..self.pos])
            .map_err(|_| "número inválido".to_string())?;
        trecho
            .parse::<f64>()
            .map(Valor::Numero)
            .map_err(|_| format!("número inválido: {}", trecho))
    }
    fn valor(&mut self) -> Result<Valor, String> {
        match self.espiar()? {
            b'{' => {
                self.pos += 1;
                let mut campos = Vec::new();
                if self.espiar()? == b'}' {
                    self.pos += 1;
                    return Ok(Valor::Objeto(campos));
                }
                loop {
                    let chave = self.texto()?;
                    self.esperar(b':')?;
                    let valor = self.valor()?;
                    campos.push((chave, valor));
                    match self.espiar()? {
                        b',' => self.pos += 1,
                        b'}' => {
                            self.pos += 1;
                            return Ok(Valor::Objeto(campos));
                        }
                        _ => return Err("JSON inválido em objeto".to_string()),
                    }
                }
            }
            b'[' => {
                self.pos += 1;
                let mut itens = Vec::new();
                if self.espiar()? == b']' {
                    self.pos += 1;
                    return Ok(Valor::Lista(itens));
                }
                loop {
                    itens.push(self.valor()?);
                    match self.espiar()? {
                        b',' => self.pos += 1,
                        b']' => {
                            self.pos += 1;
                            return Ok(Valor::Lista(itens));
                        }
                        _ => return Err("JSON inválido em lista".to_string()),
                    }
                }
            }
            b'"' => Ok(Valor::Texto(self.texto()?)),
            b't' => self.literal("true", Valor::Bool(true)),
            b'f' => self.literal("false", Valor::Bool(false)),
            b'n' => self.literal("null", Valor::Nulo),
            _ => self.numero(),
        }
    }
}

/// Analisa um documento JSON completo.
pub fn analisar(texto: &str) -> Result<Valor, String> {
    let mut leitor = Leitor {
        bytes: texto.as_bytes(),
        pos: 0,
    };
    let valor = leitor.valor()?;
    leitor.espacos();
    if leitor.pos != leitor.bytes.len() {
        return Err("lixo depois do JSON".to_string());
    }
    Ok(valor)
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn ida_e_volta() {
        let valor = Valor::objeto(vec![
            ("texto", Valor::texto("0 2 * * * /usr/bin/a\nçã")),
            ("n", Valor::inteiro(42)),
            ("lista", Valor::Lista(vec![Valor::Bool(true), Valor::Nulo])),
        ]);
        let texto = valor.para_texto();
        assert_eq!(analisar(&texto).unwrap(), valor);
        assert!(analisar("{quebrado").is_err());
        assert!(analisar("{} lixo").is_err());
    }
}
