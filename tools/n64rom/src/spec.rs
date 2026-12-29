// Reads a preprocessed spec into named segments and waves.
// Keeps the original file and line for errors, even when a directive comes from an included header.

pub mod linker;

use std::borrow::Cow;
use std::collections::HashMap;
use std::fmt;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Keyword {
    Begin(Kind),
    End(Kind),
    Name,
    Include,
    Flags,
    Entry,
    Stack,
    Address,
    Number,
    After,
    Align,
    Lba,
    MaxSize,
}

impl Keyword {
    // The line splitter and the parser must agree on which words start statements.
    fn from_word(word: &str) -> Option<Self> {
        Some(match word {
            "beginseg" => Self::Begin(Kind::Segment),
            "endseg" => Self::End(Kind::Segment),
            "beginwave" => Self::Begin(Kind::Wave),
            "endwave" => Self::End(Kind::Wave),
            "name" => Self::Name,
            "include" => Self::Include,
            "flags" => Self::Flags,
            "entry" => Self::Entry,
            "stack" => Self::Stack,
            "address" => Self::Address,
            "number" => Self::Number,
            "after" => Self::After,
            "align" => Self::Align,
            "lba" => Self::Lba,
            "maxsize" => Self::MaxSize,
            _ => return None,
        })
    }

    fn takes_value(self) -> bool {
        !matches!(self, Self::Begin(_) | Self::End(_))
    }
}

#[derive(Debug)]
enum Placement<'a> {
    Address(u32),
    Number(u32),
    After(&'a str),
}

#[derive(Clone, Copy, Debug)]
struct Location<'a> {
    file: &'a str,
    line: usize,
}

impl fmt::Display for Location<'_> {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(out, "{}:{}", self.file, self.line)
    }
}

impl Location<'_> {
    fn error(self, message: impl fmt::Display) -> String {
        format!("{self}: {message}")
    }
}

#[derive(Debug)]
struct Include<'a> {
    location: Location<'a>,
    name: &'a str,
}

#[derive(Debug, Default)]
struct Segment<'a> {
    flags: Option<&'a str>,
    entry: Option<&'a str>,
    stack: Option<&'a str>,
    placement: Option<Placement<'a>>,
    align: Option<u32>,
    maxsize: Option<u32>,
    lba: Option<u32>,
}

#[derive(Debug)]
struct Block<'a> {
    kind: Kind,
    location: Location<'a>,
    directive_locations: HashMap<Keyword, Location<'a>>,
    name: Option<&'a str>,
    includes: Vec<Include<'a>>,
    segment: Segment<'a>,
}

impl<'a> Block<'a> {
    fn error_at(&self, location: Location<'_>, message: impl fmt::Display) -> String {
        let kind = self.kind.label();
        match self.name {
            Some(name) => location.error(format_args!("{kind} {name:?}: {message}")),
            None => location.error(format_args!("{kind}: {message}")),
        }
    }

    fn error(&self, message: impl fmt::Display) -> String {
        self.error_at(self.location, message)
    }

    fn directive_error(&self, keyword: Keyword, message: impl fmt::Display) -> String {
        let location = self
            .directive_locations
            .get(&keyword)
            .unwrap_or(&self.location);
        self.error_at(*location, message)
    }

    fn placement_error(&self, message: impl fmt::Display) -> String {
        let keyword = match self.segment.placement {
            Some(Placement::Address(_)) => Keyword::Address,
            Some(Placement::Number(_)) => Keyword::Number,
            Some(Placement::After(_)) => Keyword::After,
            None => return self.error(message),
        };
        self.directive_error(keyword, message)
    }

    fn apply_directive(
        &mut self,
        location: Location<'a>,
        directive: Option<Keyword>,
        keyword: &str,
        value: &'a str,
    ) -> Result<(), String> {
        let Some(directive) = directive else {
            return Err(format!("unknown directive {keyword:?}"));
        };
        // Layout checks run after parsing. Each include already keeps its own location.
        if directive != Keyword::Include {
            self.directive_locations.insert(directive, location);
        }
        match directive {
            Keyword::Name => set_once(&mut self.name, spec_string(value)?, keyword),
            Keyword::Include => {
                self.includes.push(Include {
                    location,
                    name: spec_string(value)?,
                });
                Ok(())
            }
            _ if self.kind == Kind::Wave => Err(format!("unknown directive {keyword:?}")),
            Keyword::Flags => set_once(&mut self.segment.flags, required(value)?, keyword),
            Keyword::Entry => set_once(&mut self.segment.entry, required(value)?, keyword),
            Keyword::Stack => set_once(&mut self.segment.stack, required(value)?, keyword),
            Keyword::Address => set_once(
                &mut self.segment.placement,
                Placement::Address(directive_number(keyword, value)?),
                "address, number or after",
            ),
            Keyword::Number => set_once(
                &mut self.segment.placement,
                Placement::Number(directive_number(keyword, value)?),
                "address, number or after",
            ),
            Keyword::After => set_once(
                &mut self.segment.placement,
                Placement::After(spec_string(value)?),
                "address, number or after",
            ),
            Keyword::Align => set_once(
                &mut self.segment.align,
                directive_number(keyword, value)?,
                keyword,
            ),
            Keyword::Lba => set_once(
                &mut self.segment.lba,
                directive_number(keyword, value)?,
                keyword,
            ),
            Keyword::MaxSize => {
                let value = directive_number(keyword, value)?;
                if value == 0 {
                    return Err("maxsize must be positive".into());
                }
                set_once(&mut self.segment.maxsize, value, keyword)
            }
            Keyword::Begin(_) | Keyword::End(_) => Err(format!("unknown directive {keyword:?}")),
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

fn spec_string(value: &str) -> Result<&str, String> {
    if value.starts_with('"') {
        return quoted(value);
    }
    // Some SDK Makefiles pass names and object paths as unquoted preprocessor macros.
    if value.is_empty() || value.contains(|c: char| c.is_whitespace() || c == '"') {
        return Err("expected a name or path, quoted if it contains spaces".into());
    }
    Ok(value)
}

fn directive_number(keyword: &str, value: &str) -> Result<u32, String> {
    number(value).map_err(|error| format!("{keyword}: {error}"))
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
    file: &'a str,
    blocks: Vec<Block<'a>>,
}

pub fn parse<'a>(source: &'a str, file: &'a str) -> Result<Spec<'a>, String> {
    let mut blocks: Vec<Block<'_>> = Vec::new();
    let mut current: Option<Block<'_>> = None;

    for (location, line) in source_lines(source, file).flat_map(|(location, line)| {
        statements(line)
            .into_iter()
            .map(move |line| (location, line))
    }) {
        let (keyword, value) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
        let value = value.trim_start();
        let parsed_keyword = Keyword::from_word(keyword);

        if let Some(block) = &mut current {
            if parsed_keyword == Some(Keyword::End(block.kind)) {
                if !value.is_empty() {
                    return Err(
                        block.error_at(location, format_args!("unexpected text after {keyword}"))
                    );
                }
                let Some(name) = block.name else {
                    return Err(block.error("missing name directive"));
                };
                if let Some(previous) = blocks
                    .iter()
                    .find(|other| other.kind == block.kind && other.name == Some(name))
                {
                    return Err(
                        block.error(format_args!("already defined at {}", previous.location))
                    );
                }
                blocks.extend(current.take());
            } else {
                if matches!(parsed_keyword, Some(Keyword::Begin(_) | Keyword::End(_))) {
                    return Err(block.error_at(
                        location,
                        format_args!("expected {} before {keyword}", block.kind.end()),
                    ));
                }
                block
                    .apply_directive(location, parsed_keyword, keyword, value)
                    .map_err(|error| block.error_at(location, error))?;
            }
        } else {
            let kind = match (parsed_keyword, value) {
                (Some(Keyword::Begin(kind)), "") => kind,
                _ => {
                    return Err(location
                        .error(format_args!("expected beginseg or beginwave, got {line:?}")));
                }
            };
            current = Some(Block {
                kind,
                location,
                directive_locations: HashMap::new(),
                name: None,
                includes: Vec::new(),
                segment: Segment::default(),
            });
        }
    }

    if let Some(block) = current {
        return Err(block.error(format_args!("missing {}", block.kind.end())));
    }
    if blocks.is_empty() {
        return Err(format!("{file}: spec has no segments or waves"));
    }

    for wave in blocks.iter().filter(|block| block.kind == Kind::Wave) {
        for include in &wave.includes {
            if !blocks
                .iter()
                .any(|block| block.kind == Kind::Segment && block.name == Some(include.name))
            {
                return Err(wave.error_at(
                    include.location,
                    format_args!("include refers to unknown segment {:?}", include.name),
                ));
            }
        }
    }

    Ok(Spec { file, blocks })
}

fn statements(line: &str) -> Vec<&str> {
    // DOS headers can contribute a Ctrl+Z marker to the preprocessed spec.
    let line = line.trim().trim_matches('\u{1a}').trim();
    if line.is_empty() {
        return Vec::new();
    }
    // Specs may put several statements on one line. The first value after a
    // directive is not a new directive, even if it is an unquoted name like "include".
    let mut statements = Vec::new();
    let mut quoted = false;
    let mut at_word_start = true;
    let mut needs_value = false;
    let mut start = 0;
    for (index, c) in line.char_indices() {
        if at_word_start && !quoted && !c.is_whitespace() {
            if needs_value {
                needs_value = false;
            } else {
                let word = line[index..].split_whitespace().next().unwrap();
                if let Some(keyword) = Keyword::from_word(word) {
                    if index != 0 {
                        statements.push(line[start..index].trim_end());
                        start = index;
                    }
                    needs_value = keyword.takes_value();
                }
            }
        }
        if c == '"' {
            quoted = !quoted;
        }
        at_word_start = c.is_whitespace();
    }
    statements.push(&line[start..]);
    statements
}

fn source_lines<'a>(
    source: &'a str,
    file: &'a str,
) -> impl Iterator<Item = (Location<'a>, &'a str)> {
    let mut location = Location { file, line: 1 };
    source.lines().filter_map(move |line| {
        // GNU CPP emits a marker when it enters or leaves an include. The
        // marker's line number applies to the next line, not to the marker itself.
        if let Some(next) = line_marker(line) {
            location = next;
            return None;
        }
        let current = location;
        location.line = location.line.saturating_add(1);
        Some((current, line))
    })
}

pub(crate) fn included_files(source: &str) -> impl Iterator<Item = Cow<'_, str>> {
    source.lines().filter_map(|line| {
        let marker = line_marker(line)?;
        // Only GNU CPP's file-entry markers (flag 1) identify include inputs.
        let (_, flags) = line.rsplit_once('"')?;
        flags
            .split_whitespace()
            .any(|flag| flag == "1")
            .then(|| decode_marker_path(marker.file))
    })
}

fn decode_marker_path(path: &str) -> Cow<'_, str> {
    if !path.contains('\\') {
        return Cow::Borrowed(path);
    }

    // Decode in one pass so a literal backslash followed by n stays literal.
    let mut decoded = String::with_capacity(path.len());
    let mut chars = path.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            decoded.push(c);
            continue;
        }
        match chars.next() {
            Some('n') => decoded.push('\n'),
            Some(c @ ('"' | '\\')) => decoded.push(c),
            other => {
                decoded.push('\\');
                decoded.extend(other);
            }
        }
    }
    Cow::Owned(decoded)
}

fn line_marker(line: &str) -> Option<Location<'_>> {
    let marker = line.strip_prefix('#')?.trim_start();
    let (number, rest) = marker.split_once(char::is_whitespace)?;
    let path = rest.trim_start().strip_prefix('"')?;
    let (file, _) = path.rsplit_once('"')?;
    Some(Location {
        file,
        line: number.parse().ok()?,
    })
}

// The demo runner reads the first "wave <name>" line from inspect-spec
// to find the ELF when a Makefile calls mild without -e.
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
                    Placement::After(name) => writeln!(out, "  after: {name}")?,
                }
            }
            if let Some(align) = block.segment.align {
                writeln!(out, "  align: {align}")?;
            }
            if let Some(lba) = block.segment.lba {
                writeln!(out, "  lba: {lba}")?;
            }
            if let Some(maxsize) = block.segment.maxsize {
                writeln!(out, "  maxsize: {maxsize}")?;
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
    fn reads_disk_metadata_and_dos_eof_for_inspection() {
        let spec = parse(
            "beginseg\nname \"disk\"\nlba 50\nendseg\n\u{1a}\n",
            "demo.spec",
        )
        .unwrap();
        assert_eq!(spec.to_string(), "segment disk\n  lba: 50\n");
    }

    #[test]
    fn reads_compact_blocks_and_preserves_quoted_paths() {
        let spec = parse(
            "beginseg name \"raw\" flags RAW include \"my include path.bin\" endseg\n\u{1a}\n\n\u{1a}\nbeginwave\nname demo\ninclude raw include raw\nendwave",
            "demo.spec",
        )
        .unwrap();
        assert_eq!(
            spec.to_string(),
            "segment raw\n  flags: RAW\n  include: my include path.bin\n\nwave demo\n  include: raw\n  include: raw\n"
        );
    }

    #[test]
    fn reads_mixed_lines_and_unquoted_names_that_match_keywords() {
        let spec = parse(
            "beginseg name include endseg\nbeginwave\nname demo include include\nendwave",
            "demo.spec",
        )
        .unwrap();
        assert_eq!(
            spec.to_string(),
            "segment include\n\nwave demo\n  include: include\n"
        );
    }

    #[test]
    fn splits_compact_directives_without_consuming_keyword_values() {
        let line = concat!(
            r#"beginseg name endwave flags BOOT OBJECT include "endseg a.o" "#,
            "address 0x80000400 align 16 maxsize 64 lba 3 entry entry stack stack endseg",
        );
        assert_eq!(
            statements(line),
            [
                "beginseg",
                "name endwave",
                "flags BOOT OBJECT",
                r#"include "endseg a.o""#,
                "address 0x80000400",
                "align 16",
                "maxsize 64",
                "lba 3",
                "entry entry",
                "stack stack",
                "endseg",
            ]
        );
    }

    #[test]
    fn rejects_segment_directives_in_compact_waves() {
        let error = parse("beginwave name demo align 16 endwave", "demo.spec").unwrap_err();
        assert_eq!(
            error,
            "demo.spec:1: wave \"demo\": unknown directive \"align\""
        );
    }

    #[test]
    fn rejects_unknown_directive() {
        let error = parse("beginseg\nname \"main\"\nunknown 1\nendseg", "demo.spec").unwrap_err();
        assert_eq!(
            error,
            "demo.spec:3: segment \"main\": unknown directive \"unknown\""
        );
    }

    #[test]
    fn rejects_conflicting_placement() {
        let error = parse(
            "beginseg\nname \"main\"\nnumber 1\naddress 0x80000000\nendseg",
            "demo.spec",
        )
        .unwrap_err();
        assert_eq!(
            error,
            "demo.spec:4: segment \"main\": duplicate address, number or after"
        );
    }

    #[test]
    fn rejects_unknown_wave_member() {
        let error = parse(
            "beginwave\nname \"demo\"\ninclude \"missing\"\nendwave",
            "demo.spec",
        )
        .unwrap_err();
        assert_eq!(
            error,
            "demo.spec:3: wave \"demo\": include refers to unknown segment \"missing\""
        );
    }

    #[test]
    fn rejects_unclosed_block() {
        let error = parse("beginseg\nname \"main\"", "demo.spec").unwrap_err();
        assert_eq!(error, "demo.spec:1: segment \"main\": missing endseg");
    }

    #[test]
    fn rejects_duplicate_segments() {
        let block = "beginseg\nname \"main\"\nendseg\n";
        let error = parse(&format!("{block}{block}"), "demo.spec").unwrap_err();
        assert_eq!(
            error,
            "demo.spec:4: segment \"main\": already defined at demo.spec:1"
        );
    }

    #[test]
    fn preprocessor_markers_track_the_next_line_and_restore_the_parent_file() {
        let input = concat!(
            "# 9 \"main.spec\"\n",
            "beginseg\n",
            "# 2 \"headers/layout file.h\" 1\n",
            "name code\n",
            "\n",
            "align 64\n",
            "# 11 \"main.spec\" 2\n",
            "endseg\n",
        );
        let mapped: Vec<_> = source_lines(input, "fallback.spec")
            .map(|(location, line)| (location.file, location.line, line))
            .collect();
        assert_eq!(
            mapped,
            [
                ("main.spec", 9, "beginseg"),
                ("headers/layout file.h", 2, "name code"),
                ("headers/layout file.h", 3, ""),
                ("headers/layout file.h", 4, "align 64"),
                ("main.spec", 11, "endseg"),
            ]
        );
    }

    #[test]
    fn invalid_number_reports_the_directive_and_included_file() {
        let source = "# 20 \"layout.h\" 1\nbeginseg\nname code\nalign wrong\nendseg";
        let error = parse(source, "demo.spec").unwrap_err();
        assert_eq!(
            error,
            r#"layout.h:22: segment "code": align: expected a 32-bit unsigned integer, got "wrong""#
        );
    }
}
