//! Deterministic LaTeX-subset to static MathML renderer.
//!
//! The goal is faithful display of common note-taking math without script or
//! network access. Unsupported commands are preserved as escaped `<mtext>`
//! rather than dropped, so export never silently loses source content.

pub(crate) fn render(tex: &str, display: bool) -> String {
    let mut parser = Parser {
        chars: tex.chars().collect(),
        position: 0,
    };
    let body = parser.parse_expression();
    let class = if display {
        "md-math-block"
    } else {
        "md-inline-math"
    };
    format!(
        "<math xmlns=\"http://www.w3.org/1998/Math/MathML\" class=\"{class}\" display=\"{}\" displaystyle=\"{}\">{body}</math>",
        if display { "block" } else { "inline" },
        if display { "true" } else { "false" }
    )
}

struct Parser {
    chars: Vec<char>,
    position: usize,
}

impl Parser {
    fn peek(&self) -> Option<char> {
        self.chars.get(self.position).copied()
    }

    fn next(&mut self) -> Option<char> {
        let character = self.peek()?;
        self.position += 1;
        Some(character)
    }

    fn skip_space(&mut self) {
        while self.peek().is_some_and(char::is_whitespace) {
            self.position += 1;
        }
    }

    fn parse_expression(&mut self) -> String {
        let mut out = String::new();
        loop {
            self.skip_space();
            if self.peek().is_none() || self.peek() == Some('}') {
                break;
            }
            out.push_str(&self.parse_scripted_atom());
        }
        out
    }

    fn parse_scripted_atom(&mut self) -> String {
        let base = self.parse_atom();
        let mut subscript = None;
        let mut superscript = None;
        loop {
            self.skip_space();
            match self.peek() {
                Some('_') if subscript.is_none() => {
                    self.position += 1;
                    subscript = Some(self.parse_required_group());
                }
                Some('^') if superscript.is_none() => {
                    self.position += 1;
                    superscript = Some(self.parse_required_group());
                }
                _ => break,
            }
        }
        match (subscript, superscript) {
            (Some(sub), Some(sup)) => {
                format!("<msubsup>{base}{sub}{sup}</msubsup>")
            }
            (Some(sub), None) => format!("<msub>{base}{sub}</msub>"),
            (None, Some(sup)) => format!("<msup>{base}{sup}</msup>"),
            (None, None) => base,
        }
    }

    fn parse_required_group(&mut self) -> String {
        self.skip_space();
        if self.peek() == Some('{') {
            self.position += 1;
            let body = self.parse_expression();
            if self.peek() == Some('}') {
                self.position += 1;
            }
            body
        } else {
            self.parse_atom()
        }
    }

    fn parse_atom(&mut self) -> String {
        let Some(character) = self.next() else {
            return String::new();
        };
        match character {
            '{' => {
                let body = self.parse_expression();
                if self.peek() == Some('}') {
                    self.position += 1;
                }
                format!("<mrow>{body}</mrow>")
            }
            '}' => "<mo>}</mo>".to_string(),
            '\\' => self.parse_command(),
            '0'..='9' => {
                let mut number = character.to_string();
                while self.peek().is_some_and(|next| next.is_ascii_digit() || next == '.') {
                    number.push(self.next().unwrap());
                }
                format!("<mn>{}</mn>", escape_xml(&number))
            }
            'a'..='z' | 'A'..='Z' => {
                let mut identifier = character.to_string();
                while self.peek().is_some_and(|next| next.is_ascii_alphabetic()) {
                    identifier.push(self.next().unwrap());
                }
                format!("<mi>{}</mi>", escape_xml(&identifier))
            }
            _ => format!("<mo>{}</mo>", escape_xml(&operator(character))),
        }
    }

    fn parse_command(&mut self) -> String {
        let Some(first) = self.next() else {
            return "<mtext>\\</mtext>".to_string();
        };
        if !first.is_ascii_alphabetic() {
            return match first {
                ',' | ';' | ':' | ' ' => "<mspace width=\"0.25em\"/>".to_string(),
                '!' => "<mspace width=\"-0.2em\"/>".to_string(),
                '\\' => "<mspace width=\"1em\"/>".to_string(),
                '{' | '}' | '%' | '&' | '#' | '_' => {
                    format!("<mo>{}</mo>", escape_xml(&first.to_string()))
                }
                _ => format!("<mo>{}</mo>", escape_xml(&operator(first))),
            };
        }

        let mut name = first.to_string();
        while self.peek().is_some_and(|next| next.is_ascii_alphabetic()) {
            name.push(self.next().unwrap());
        }

        match name.as_str() {
            "frac" | "dfrac" | "tfrac" => {
                let numerator = self.parse_required_group();
                let denominator = self.parse_required_group();
                format!("<mfrac>{numerator}{denominator}</mfrac>")
            }
            "sqrt" => {
                self.skip_space();
                if self.peek() == Some('[') {
                    self.position += 1;
                    let mut degree = String::new();
                    while let Some(character) = self.next() {
                        if character == ']' {
                            break;
                        }
                        degree.push(character);
                    }
                    let radicand = self.parse_required_group();
                    format!("<mroot>{radicand}<mrow>{}</mrow></mroot>", escape_xml(&degree))
                } else {
                    let radicand = self.parse_required_group();
                    format!("<msqrt>{radicand}</msqrt>")
                }
            }
            "text" | "textrm" | "textnormal" | "textbf" | "textit" | "mathrm" | "mathbf"
            | "mathit" | "mathsf" | "mathtt" | "operatorname" => {
                let text = self.parse_raw_group();
                format!("<mtext>{}</mtext>", escape_xml(&text))
            }
            "left" | "right" => {
                self.skip_space();
                match self.next() {
                    Some('\\') => self.parse_command(),
                    Some(delimiter) => {
                        format!("<mo>{}</mo>", escape_xml(&operator(delimiter)))
                    }
                    None => String::new(),
                }
            }
            "qquad" => "<mspace width=\"2em\"/>".to_string(),
            "quad" => "<mspace width=\"1em\"/>".to_string(),
            "ldots" | "dots" | "cdots" => "<mo>…</mo>".to_string(),
            "times" => "<mo>×</mo>".to_string(),
            "cdot" => "<mo>⋅</mo>".to_string(),
            "div" => "<mo>÷</mo>".to_string(),
            "pm" => "<mo>±</mo>".to_string(),
            "mp" => "<mo>∓</mo>".to_string(),
            "neq" | "ne" => "<mo>≠</mo>".to_string(),
            "leq" | "le" => "<mo>≤</mo>".to_string(),
            "geq" | "ge" => "<mo>≥</mo>".to_string(),
            "approx" => "<mo>≈</mo>".to_string(),
            "equiv" => "<mo>≡</mo>".to_string(),
            "infty" => "<mo>∞</mo>".to_string(),
            "sum" => "<mo>∑</mo>".to_string(),
            "prod" => "<mo>∏</mo>".to_string(),
            "int" => "<mo>∫</mo>".to_string(),
            "partial" => "<mo>∂</mo>".to_string(),
            "nabla" => "<mo>∇</mo>".to_string(),
            "to" | "rightarrow" => "<mo>→</mo>".to_string(),
            "leftarrow" => "<mo>←</mo>".to_string(),
            "Rightarrow" => "<mo>⇒</mo>".to_string(),
            "Leftarrow" => "<mo>⇐</mo>".to_string(),
            "in" => "<mo>∈</mo>".to_string(),
            "notin" => "<mo>∉</mo>".to_string(),
            "subset" => "<mo>⊂</mo>".to_string(),
            "supset" => "<mo>⊃</mo>".to_string(),
            "cup" => "<mo>∪</mo>".to_string(),
            "cap" => "<mo>∩</mo>".to_string(),
            "forall" => "<mo>∀</mo>".to_string(),
            "exists" => "<mo>∃</mo>".to_string(),
            "emptyset" => "<mo>∅</mo>".to_string(),
            _ => {
                if let Some(greek) = greek(&name) {
                    format!("<mi>{greek}</mi>")
                } else if let Some(operator) = named_operator(&name) {
                    format!("<mo>{operator}</mo>")
                } else {
                    format!("<mtext>\\{}</mtext>", escape_xml(&name))
                }
            }
        }
    }

    fn parse_raw_group(&mut self) -> String {
        self.skip_space();
        if self.peek() != Some('{') {
            return self.parse_atom();
        }
        self.position += 1;
        let mut depth = 1;
        let mut text = String::new();
        while let Some(character) = self.next() {
            match character {
                '{' => {
                    depth += 1;
                    text.push(character);
                }
                '}' => {
                    depth -= 1;
                    if depth == 0 {
                        break;
                    }
                    text.push(character);
                }
                _ => text.push(character),
            }
        }
        text
    }
}

fn operator(character: char) -> String {
    match character {
        '*' => "∗".to_string(),
        '-' => "−".to_string(),
        '<' => "<".to_string(),
        '>' => ">".to_string(),
        _ => character.to_string(),
    }
}

fn greek(name: &str) -> Option<&'static str> {
    Some(match name {
        "alpha" => "α",
        "beta" => "β",
        "gamma" => "γ",
        "delta" => "δ",
        "epsilon" => "ϵ",
        "varepsilon" => "ε",
        "zeta" => "ζ",
        "eta" => "η",
        "theta" => "θ",
        "vartheta" => "ϑ",
        "iota" => "ι",
        "kappa" => "κ",
        "lambda" => "λ",
        "mu" => "μ",
        "nu" => "ν",
        "xi" => "ξ",
        "pi" => "π",
        "rho" => "ρ",
        "sigma" => "σ",
        "tau" => "τ",
        "upsilon" => "υ",
        "phi" => "ϕ",
        "varphi" => "φ",
        "chi" => "χ",
        "psi" => "ψ",
        "omega" => "ω",
        "Gamma" => "Γ",
        "Delta" => "Δ",
        "Theta" => "Θ",
        "Lambda" => "Λ",
        "Xi" => "Ξ",
        "Pi" => "Π",
        "Sigma" => "Σ",
        "Phi" => "Φ",
        "Psi" => "Ψ",
        "Omega" => "Ω",
        _ => return None,
    })
}

fn named_operator(name: &str) -> Option<&'static str> {
    Some(match name {
        "sin" => "sin",
        "cos" => "cos",
        "tan" => "tan",
        "log" => "log",
        "ln" => "ln",
        "exp" => "exp",
        "lim" => "lim",
        "max" => "max",
        "min" => "min",
        "det" => "det",
        "gcd" => "gcd",
        _ => return None,
    })
}

fn escape_xml(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}