use crate::Environment;
use cssparser::{Parser, ParserInput, Token};
use lightningcss::properties::{Property, PropertyId};

pub fn px(n: f64) -> String {
    let n = (n.clamp(-1e9, 1e9) * 1e6).round() / 1e6;
    if n == 0. {
        "0px".into()
    } else {
        format!("{n}px")
    }
}

#[derive(Clone, Copy)]
pub struct QuerySize {
    width: f64,
    height: f64,
    inline: f64,
    block: f64,
}
impl QuerySize {
    pub fn viewport(env: &Environment) -> Self {
        Self {
            width: env.width,
            height: env.height,
            inline: env.width,
            block: env.height,
        }
    }
    pub fn descend(mut self, container: Option<&crate::Container>, vertical: bool) -> Self {
        if let Some(c) = container {
            self.width = c.width;
            if vertical {
                self.block = c.width
            } else {
                self.inline = c.width
            }
            if let Some(h) = c.height {
                self.height = h;
                if vertical {
                    self.inline = h
                } else {
                    self.block = h
                }
            }
        }
        self
    }
}

pub struct Metrics<'a> {
    pub query: QuerySize,
    pub em: f64,
    pub rem: f64,
    pub env: &'a Environment,
}
impl Metrics<'_> {
    fn scale(&self, unit: &str) -> Option<f64> {
        let (w, h) = (self.env.width * 0.01, self.env.height * 0.01);
        Some(match unit.to_ascii_lowercase().as_str() {
            "cqw" => self.query.width / 100.,
            "cqh" => self.query.height / 100.,
            "cqi" => self.query.inline / 100.,
            "cqb" => self.query.block / 100.,
            "cqmin" => self.query.inline.min(self.query.block) / 100.,
            "cqmax" => self.query.inline.max(self.query.block) / 100.,
            "px" => 1.,
            "em" => self.em,
            "rem" => self.rem,
            "in" => 96.,
            "cm" => 96. / 2.54,
            "q" => 96. / 101.6,
            "mm" => 96. / 25.4,
            "pt" => 96. / 72.,
            "pc" => 16.,
            "vw" | "vi" | "svw" | "lvw" | "dvw" | "svi" | "lvi" | "dvi" => w,
            "vh" | "vb" | "svh" | "lvh" | "dvh" | "svb" | "lvb" | "dvb" => h,
            "vmin" | "svmin" | "lvmin" | "dvmin" => w.min(h),
            "vmax" | "svmax" | "lvmax" | "dvmax" => w.max(h),
            _ => return None,
        })
    }
    fn tokens<'i>(
        &self,
        p: &mut Parser<'i, '_>,
        percent: bool,
        out: &mut String,
    ) -> Result<(), cssparser::ParseError<'i, ()>> {
        loop {
            let pos = p.position();
            let Ok(t) = p.next_including_whitespace_and_comments().cloned() else {
                break;
            };
            let raw = p.slice_from(pos);
            match t {
                Token::Dimension { ref unit, .. } if self.scale(unit).is_some() => {
                    if let Some(n) = raw
                        .get(..raw.len().saturating_sub(unit.len()))
                        .and_then(|v| v.parse::<f64>().ok())
                    {
                        out.push_str(&px(n * self.scale(unit).unwrap_or(1.)));
                    } else {
                        out.push_str(raw)
                    }
                }
                Token::Percentage { unit_value, .. } if percent => {
                    let n = raw
                        .trim_end_matches('%')
                        .parse::<f64>()
                        .unwrap_or(unit_value as f64 * 100.);
                    out.push_str(&px(n * self.em / 100.))
                }
                Token::Function(_)
                | Token::ParenthesisBlock
                | Token::SquareBracketBlock
                | Token::CurlyBracketBlock => {
                    out.push_str(raw);
                    let close = match t {
                        Token::SquareBracketBlock => ']',
                        Token::CurlyBracketBlock => '}',
                        _ => ')',
                    };
                    p.parse_nested_block(|sub| self.tokens(sub, percent, out))?;
                    out.push(close);
                }
                _ => out.push_str(raw),
            }
        }
        Ok(())
    }

    pub fn convert(&self, name: &str, s: &str) -> String {
        let mut src = ParserInput::new(s);
        let mut parser = Parser::new(&mut src);
        let mut out = String::new();
        if self
            .tokens(
                &mut parser,
                matches!(name, "font-size" | "line-height"),
                &mut out,
            )
            .is_err()
        {
            return s.into();
        }
        if [
            "calc(", "min(", "max(", "clamp(", "round(", "abs(", "hypot(",
        ]
        .iter()
        .any(|op| out.contains(op))
            && let Ok(p) = Property::parse_string(PropertyId::from(name), &out, Default::default())
            && !matches!(p, Property::Unparsed(_) | Property::Custom(_))
            && let Ok(css) = p.value_to_css_string(Default::default())
        {
            return css;
        }
        out
    }
}
