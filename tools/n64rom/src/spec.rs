pub mod linker;

use std::fmt;

#[derive(Debug, PartialEq, Eq)]
enum Kind {
    Segment,
    Wave,
}

impl Kind {
    fn label(&self) -> &'static str {
        match self {
            Self::Segment => "segment",
            Self::Wave => "wave",
        }
    }

    fn end(&self) -> &'static str {
        match self {
            Self::Segment => "endseg",
            Self::Wave => "endwave",
        }
    }
}

#[derive(Debug)]
enum Placement {
    Address(u32),
    Number(u32),
}

#[derive(Debug)]
struct Include<'a> {
    line: usize,
    name: &'a str,
}

#[derive(Debug, Default)]
struct Segment<'a> {
    flags: Option<&'a str>,
    entry: Option<&'a str>,
    stack: Option<&'a str>,
    placement: Option<Placement>,
}

#[derive(Debug)]
struct Block<'a> {
    kind: Kind,
    line: usize,
    name: Option<&'a str>,
    includes: Vec<Include<'a>>,
    segment: Segment<'a>,
}

impl<'a> Block<'a> {
    fn directive(&mut self, line: usize, keyword: &str, value: &'a str) -> Result<(), String> {
        match keyword {
            "name" => set_once(&mut self.name, quoted(value)?, keyword),
            "include" => {
                self.includes.push(Include {
                    line,
                    name: quoted(value)?,
                });
                Ok(())
            }
            _ if self.kind == Kind::Wave => Err(format!("unsupported wave directive: {keyword}")),
            "flags" => set_once(&mut self.segment.flags, required(value)?, keyword),
            "entry" => set_once(&mut self.segment.entry, required(value)?, keyword),
            "stack" => set_once(&mut self.segment.stack, required(value)?, keyword),
            "address" => set_once(
                &mut self.segment.placement,
                Placement::Address(number(value)?),
                "address or number",
            ),
            "number" => set_once(
                &mut self.segment.placement,
                Placement::Number(number(value)?),
                "address or number",
            ),
            _ => Err(format!("unsupported segment directive: {keyword}")),
        }
    }
}

fn set_once<T>(field: &mut Option<T>, value: T, keyword: &str) -> Result<(), String> {
    if field.is_some() {
        return Err(format!("duplicate {keyword}"));
    }
    *field = Some(value);
    Ok(())
}

fn required(value: &str) -> Result<&str, String> {
    if value.is_empty() {
        return Err("missing value".into());
    }
    Ok(value)
}

fn quoted(value: &str) -> Result<&str, String> {
    value
        .strip_prefix('"')
        .and_then(|value| value.strip_suffix('"'))
        .filter(|value| !value.is_empty() && !value.contains('"'))
        .ok_or_else(|| "expected one nonempty quoted string".into())
}

fn number(value: &str) -> Result<u32, String> {
    let parsed = match value
        .strip_prefix("0x")
        .or_else(|| value.strip_prefix("0X"))
    {
        Some(hex) => u32::from_str_radix(hex, 16),
        None => value.parse(),
    };
    parsed.map_err(|_| format!("expected a 32-bit unsigned integer, got {value:?}"))
}

#[derive(Debug)]
pub struct Spec<'a> {
    blocks: Vec<Block<'a>>,
}

pub fn parse(source: &str) -> Result<Spec<'_>, String> {
    let mut blocks: Vec<Block<'_>> = Vec::new();
    let mut current: Option<Block<'_>> = None;

    for (index, line) in source.lines().enumerate() {
        let line_number = index + 1;
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let (keyword, value) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
        let value = value.trim_start();
        let error = |message| at(line_number, message);

        if let Some(block) = &mut current {
            if keyword == block.kind.end() {
                if !value.is_empty() {
                    return Err(error(format!("unexpected text after {keyword}")));
                }
                let Some(name) = block.name else {
                    return Err(at(
                        block.line,
                        format!("{} has no name", block.kind.label()),
                    ));
                };
                if blocks
                    .iter()
                    .any(|other| other.kind == block.kind && other.name == Some(name))
                {
                    return Err(error(format!("duplicate {} {name:?}", block.kind.label())));
                }
                blocks.extend(current.take());
            } else {
                block
                    .directive(line_number, keyword, value)
                    .map_err(error)?;
            }
        } else {
            let kind = match (keyword, value) {
                ("beginseg", "") => Kind::Segment,
                ("beginwave", "") => Kind::Wave,
                _ => {
                    return Err(error(format!(
                        "expected beginseg or beginwave, got {line:?}"
                    )));
                }
            };
            current = Some(Block {
                kind,
                line: line_number,
                name: None,
                includes: Vec::new(),
                segment: Segment::default(),
            });
        }
    }

    if let Some(block) = current {
        return Err(at(block.line, format!("missing {}", block.kind.end())));
    }
    if blocks.is_empty() {
        return Err("spec has no segments or waves".into());
    }

    for wave in blocks.iter().filter(|block| block.kind == Kind::Wave) {
        for include in &wave.includes {
            if !blocks
                .iter()
                .any(|block| block.kind == Kind::Segment && block.name == Some(include.name))
            {
                return Err(at(
                    include.line,
                    format!("unknown segment {:?}", include.name),
                ));
            }
        }
    }

    Ok(Spec { blocks })
}

fn at(line: usize, message: String) -> String {
    format!("preprocessed line {line}: {message}")
}

impl fmt::Display for Spec<'_> {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (index, block) in self.blocks.iter().enumerate() {
            if index != 0 {
                writeln!(out)?;
            }
            writeln!(
                out,
                "{} {}",
                block.kind.label(),
                block.name.unwrap_or_default()
            )?;
            if let Some(flags) = block.segment.flags {
                writeln!(out, "  flags: {flags}")?;
            }
            if let Some(placement) = &block.segment.placement {
                match placement {
                    Placement::Address(address) => writeln!(out, "  address: 0x{address:08x}")?,
                    Placement::Number(number) => writeln!(out, "  number: {number}")?,
                }
            }
            if let Some(entry) = block.segment.entry {
                writeln!(out, "  entry: {entry}")?;
            }
            if let Some(stack) = block.segment.stack {
                writeln!(out, "  stack: {stack}")?;
            }
            for include in &block.includes {
                writeln!(out, "  include: {}", include.name)?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_unknown_directive() {
        let error = parse("beginseg\nname \"main\"\nunknown 1\nendseg").unwrap_err();
        assert_eq!(
            error,
            "preprocessed line 3: unsupported segment directive: unknown"
        );
    }

    #[test]
    fn rejects_conflicting_placement() {
        let error =
            parse("beginseg\nname \"main\"\nnumber 1\naddress 0x80000000\nendseg").unwrap_err();
        assert_eq!(error, "preprocessed line 4: duplicate address or number");
    }

    #[test]
    fn rejects_unknown_wave_member() {
        let error = parse("beginwave\nname \"demo\"\ninclude \"missing\"\nendwave").unwrap_err();
        assert_eq!(error, "preprocessed line 3: unknown segment \"missing\"");
    }

    #[test]
    fn rejects_unclosed_block() {
        let error = parse("beginseg\nname \"main\"").unwrap_err();
        assert_eq!(error, "preprocessed line 1: missing endseg");
    }

    #[test]
    fn rejects_duplicate_segments() {
        let block = "beginseg\nname \"main\"\nendseg\n";
        let error = parse(&format!("{block}{block}")).unwrap_err();
        assert_eq!(error, "preprocessed line 6: duplicate segment \"main\"");
    }
}
