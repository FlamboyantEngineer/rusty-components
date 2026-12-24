//! What a LaTeX source is refused for before `pulldown-latex` reads it (RC-MATH-PREVIEW-1.5): its
//! parser calls itself once for each command that stands as another command's argument, and takes
//! some characters outside ASCII for one byte. Neither a stack that overflows nor, on the web, a
//! panic can be caught.

/// How deep commands may stand as each other's arguments without braces (`\sqrt\hat x` is two
/// deep), far past real math. In braces they may nest up to the markup's own limit.
const MAX_ARGUMENT_DEPTH: usize = 32;
/// How many arguments macros may leave open between them, for the same reason.
const MAX_OPEN_IN_MACROS: usize = 64;
/// How many commands that draw nothing (`\relax` and definitions) may follow one another: the
/// parser calls itself once more for each. It expands macros up to 64 deep.
const MAX_SILENT: usize = 512;
const MACRO_DEPTH: usize = 64;
/// How many arguments a macro's parameter may take: it can stand for any command.
const MOST_ARGUMENTS: usize = 6;

/// Why `source` is not parsed: a reason for the reader, or `None` for a source that is safe to.
pub(super) fn refusal(source: &str) -> Option<&'static str> {
    if misreads_characters(source) {
        return Some("expected a number after the command");
    }
    let mut arguments = Arguments::default();
    if arguments.read(source).is_none() {
        return Some("commands are nested too deep without braces");
    }
    arguments
        .may_be_silent()
        .then_some("too many commands in a row draw nothing")
}

/// `source` with every white space as a plain one: the parser drops one byte for it.
pub(super) fn plain_spaces(source: &str) -> String {
    source
        .chars()
        .map(|c| match c {
            '\n' => '\n',
            c if c.is_whitespace() => ' ',
            c => c,
        })
        .collect()
}

/// Whether the parser would cut `source` inside a character: where it reads a number (`\char`,
/// the pairs of `alignat`) or a hexadecimal color.
fn misreads_characters(source: &str) -> bool {
    if source.is_ascii() {
        return false;
    }
    let mut numbers = false;
    let mut colors = false;
    let mut any_color = false;
    let mut aliases = false;
    let mut defines = false;
    let mut pieces = false;
    let mut rest = source;
    while let Some(at) = rest.find('\\') {
        let (name, after) = command(rest.get(at + 1..).unwrap_or_default());
        let next = after.trim_start();
        match name {
            "char" => {
                numbers = true;
                if next.starts_with(|c: char| !c.is_ascii()) {
                    return true;
                }
            }
            "begin" if next.starts_with("{align") => {
                numbers |= next.starts_with("{alignat") || next.starts_with("{alignedat");
                let argument = next
                    .split_once('}')
                    .map_or("", |(_, rest)| rest.trim_start());
                if let Some(pairs) = argument.strip_prefix('{')
                    && numbers
                    && pairs.starts_with(|c: char| !c.is_ascii())
                {
                    return true;
                }
            }
            name if name.contains("color") => {
                // The arguments that follow: `{#rrggbb}`, twice for a framed box.
                let mut arguments = next;
                let read = if name == "fcolorbox" { 2 } else { 1 };
                let mut fixed = 0;
                let mut index = 0;
                while let Some((color, rest)) = arguments
                    .strip_prefix('{')
                    .and_then(|rest| rest.split_once('}'))
                {
                    if color.starts_with('#') && !color.is_ascii() {
                        return true;
                    }
                    fixed += usize::from(index < read && is_fixed_color(color));
                    index += 1;
                    arguments = rest.trim_start();
                }
                colors |= fixed < read;
                any_color = true;
            }
            // A macro may put a name together from pieces.
            "c" | "ch" | "cha" => pieces = true,
            name => {
                defines |= defines_macro(name);
                aliases |= matches!(name, "let" | "futurelet");
            }
        }
        rest = after;
    }
    // Another name for a color command takes its color from anywhere.
    colors |= aliases && any_color;
    // A macro may bring the character and the command together.
    defines && (numbers || colors || pieces)
}

/// Whether no macro can change the color between the braces of a color command: a name, or
/// hexadecimal digits that are not a macro's parameter (`#1`).
fn is_fixed_color(color: &str) -> bool {
    match color.strip_prefix('#') {
        Some(digits) => {
            digits.len() >= 3
                && digits.bytes().all(|b| b.is_ascii_hexdigit())
                && !digits.starts_with(|c: char| ('1'..='9').contains(&c))
        }
        None => !color.is_empty() && color.bytes().all(|b| b.is_ascii_alphabetic()),
    }
}

/// The command name at the start of `text`, which follows a backslash, and what follows it.
fn command(text: &str) -> (&str, &str) {
    let letters = text
        .find(|c: char| !c.is_ascii_alphabetic())
        .unwrap_or(text.len());
    let end = if letters == 0 {
        text.chars().next().map_or(0, char::len_utf8)
    } else {
        letters
    };
    text.split_at(end)
}

fn defines_macro(name: &str) -> bool {
    matches!(
        name,
        "def" | "let" | "futurelet" | "newcommand" | "renewcommand" | "providecommand"
    )
}

/// How many arguments command `name` takes; none for one that takes none or is unknown, which
/// the parser refuses.
fn arguments_of(name: &str) -> usize {
    match name {
        "genfrac" => 6,
        "fcolorbox" | "sideset" | "buildrel" | "Space" => 3,
        "frac" | "cfrac" | "dfrac" | "tfrac" | "binom" | "dbinom" | "tbinom" | "overset"
        | "stackrel" | "underset" | "textcolor" | "colorbox" => 2,
        "operatorname" | "pmod" | "boldsymbol" | "bar" | "acute" | "breve" | "check" | "dot"
        | "ddot" | "grave" | "hat" | "tilde" | "vec" | "xleftarrow" | "xrightarrow"
        | "substack" | "sqrt" | "not" | "cancel" | "color" | "begin" | "end" | "hspace" => 1,
        // `\mathbf`, `\symbf`, `\text`, `\textbf`, `\overline`, `\underbrace`, `\widehat`…
        _ if [
            "math", "sym", "text", "over", "Over", "under", "wide", "phantom",
        ]
        .iter()
        .any(|family| name.starts_with(family))
            && name != "over"
            && name != "textstyle" =>
        {
            1
        }
        _ => 0,
    }
}

/// A command, script or macro parameter whose arguments are still to come.
#[derive(Clone, Copy)]
struct Open {
    left: usize,
    kind: Kind,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Command,
    Script,
    Parameter,
}

/// One group's commands with arguments still to come, each the argument of the one before.
#[derive(Default)]
struct Group {
    open: Vec<Open>,
    /// A `[…]` group, which fills no argument.
    optional: bool,
    /// A macro is defined in it, so a group in it may be that macro's replacement text.
    defines: bool,
}

/// Follows which commands stand as each other's arguments.
#[derive(Default)]
struct Arguments {
    groups: Vec<Group>,
    current: Group,
    /// The macro definitions, and the most arguments one group left open at its end.
    macros: usize,
    left_open: usize,
    /// A command took a token without braces as its argument, or lacked one.
    bare: bool,
    /// A macro's parameters end at text, which hands on its arguments without braces.
    delimited: bool,
    /// Some macro has parameters.
    parameters: bool,
    /// How many `\relax` stand before any macro, outside groups: each is read once.
    relaxed_once: usize,
    /// How many `\relax`, and definitions within groups, a macro may repeat.
    relaxed: usize,
    inner_macros: usize,
}

impl Arguments {
    /// Reads `source`: `None` when its commands nest too deep, or its macros may make them.
    fn read(&mut self, source: &str) -> Option<()> {
        let mut rest = source;
        // The last token was a command, so `[…]` is its option.
        let mut after_command = false;
        while let Some(token) = rest.chars().next() {
            let was_command = std::mem::take(&mut after_command);
            rest = rest.get(token.len_utf8()..).unwrap_or_default();
            match token {
                '\\' => {
                    let (name, after) = command(rest);
                    rest = after;
                    if defines_macro(name) {
                        rest = self.define(name, rest)?;
                        continue;
                    }
                    if name == "relax" {
                        if self.macros == 0 && self.groups.is_empty() {
                            self.relaxed_once += 1;
                        } else {
                            self.relaxed += 1;
                        }
                    }
                    let left = arguments_of(name);
                    after_command = left > 0;
                    self.open(left, Kind::Command)?;
                }
                '%' => rest = rest.split_once('\n').map_or("", |(_, rest)| rest),
                '^' | '_' => self.open(1, Kind::Script)?,
                '#' => {
                    rest = rest.trim_start_matches('#');
                    rest = rest
                        .strip_prefix(|c: char| c.is_ascii_digit())
                        .unwrap_or(rest);
                    self.open(MOST_ARGUMENTS, Kind::Parameter)?;
                }
                '{' => self.enter(false),
                '[' if was_command => self.enter(true),
                ']' if self.current.optional => self.leave(),
                '}' => {
                    while self.current.optional {
                        self.leave();
                    }
                    self.leave();
                    self.fill(true);
                }
                c if c.is_whitespace() => after_command = was_command,
                _ => self.fill(false),
            }
        }
        while !self.groups.is_empty() {
            self.leave();
        }
        self.leave();
        let safe = self.macros == 0
            || (self.macros * self.left_open <= MAX_OPEN_IN_MACROS
                && !(self.delimited && self.bare));
        safe.then_some(())
    }

    /// Whether, once read, the source may hold a run of commands that draw nothing too long for
    /// the parser's stack. A parameter could repeat a `\relax` any number of times.
    fn may_be_silent(&self) -> bool {
        let repeats = if self.macros == 0 { 1 } else { MACRO_DEPTH };
        let silent = self.macros + self.relaxed_once + (self.relaxed + self.inner_macros) * repeats;
        silent > MAX_SILENT || self.parameters && self.relaxed > 0
    }

    /// Reads a definition up to its replacement text.
    fn define<'a>(&mut self, name: &str, rest: &'a str) -> Option<&'a str> {
        self.macros += 1;
        self.current.defines = true;
        self.inner_macros += usize::from(!self.groups.is_empty());
        let rest = rest.trim_start();
        let named = rest.strip_prefix('{').unwrap_or(rest).trim_start();
        // A macro that names the macros it defines could make any number of them.
        let after_name = command(named.strip_prefix('\\')?).1;
        if name != "def" {
            // `\newcommand{\name}[n]{…}` and `\let\name=…` read on as they stand.
            let rest = after_name.strip_prefix('}').unwrap_or(after_name);
            self.parameters |= rest.trim_start().starts_with('[');
            return Some(rest);
        }
        let Some((parameters, _)) = after_name.split_once('{') else {
            return Some(after_name);
        };
        self.parameters |= parameters.contains('#');
        self.delimited |=
            parameters
                .trim_end_matches('#')
                .split('#')
                .enumerate()
                .any(|(index, text)| {
                    let text = if index == 0 {
                        text
                    } else {
                        text.get(1..).unwrap_or_default()
                    };
                    !text.trim().is_empty()
                });
        Some(after_name.get(parameters.len()..).unwrap_or_default())
    }

    /// Opens a token that takes `arguments`, or fills one with it when it takes none.
    fn open(&mut self, left: usize, kind: Kind) -> Option<()> {
        if left == 0 {
            self.fill(false);
            return Some(());
        }
        self.bare |= self
            .current
            .open
            .last()
            .is_some_and(|open| open.kind == Kind::Command);
        self.current.open.push(Open { left, kind });
        (self.current.open.len() <= MAX_ARGUMENT_DEPTH).then_some(())
    }

    /// Gives the innermost open command an argument; one that has all of them is the next one's.
    fn fill(&mut self, braces: bool) {
        self.bare |= !braces
            && self
                .current
                .open
                .last()
                .is_some_and(|open| open.kind == Kind::Command);
        while let Some(open) = self.current.open.last_mut() {
            open.left -= 1;
            if open.left > 0 {
                break;
            }
            self.current.open.pop();
        }
    }

    fn enter(&mut self, optional: bool) {
        self.groups.push(std::mem::replace(
            &mut self.current,
            Group {
                open: Vec::new(),
                optional,
                defines: false,
            },
        ));
    }

    fn leave(&mut self) {
        // A parameter alone in the braces of a command's argument, as in `\mathbf{#1}`, hands
        // nothing on: whatever it stands for ends with the braces.
        let ends_with_its_braces = !self.current.optional
            && matches!(self.current.open.as_slice(), [open] if open.kind == Kind::Parameter)
            && self.groups.last().is_some_and(|around| {
                !around.defines
                    && around
                        .open
                        .last()
                        .is_some_and(|open| open.kind == Kind::Command)
            });
        if !ends_with_its_braces {
            self.left_open = self.left_open.max(self.current.open.len());
        }
        self.bare |= self
            .current
            .open
            .iter()
            .any(|open| open.kind == Kind::Command);
        self.current = self.groups.pop().unwrap_or_default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // RC-MATH-PREVIEW-1.5: real math passes, whatever its macros.
    #[test]
    fn real_math_passes() {
        for source in [
            r"\sqrt{\sqrt{x}} + \hat x^2_i",
            r"\frac12 + \frac\pi2 + \sqrt[3]{x^2}",
            r"\mathbf\Sigma \vec\alpha \not\in",
            r"\def\R{\mathbb R}\def\v#1{\mathbf#1}\v x \in \R",
            r"\def\bb{\mathbb}\bb R \times \bb C",
            r"\newcommand{\pair}[2]{\left(#1, #2\right)}\pair{a}{b}",
            r"\def\at(#1){\left.#1\right|}\at(x)",
            r"\begin{pmatrix}a & b \\ c & d\end{pmatrix}",
            "\\text{é} + \\textcolor{red}{日}",
            "\\begin{aligned}é &= 1\\end{aligned}",
            // Colors no macro can change, and `\relax` before any macro.
            "\\newcommand{\\v}[1]{\\mathbf{#1}}\\v{x} + \\color{red}y \\text{ pour été}",
            "\\newcommand{\\v}[1]{\\fcolorbox{#0af}{white}{#1}}\\v{é}",
            r"\relax\newcommand{\v}[1]{\mathbf{#1}}\v{x}",
        ] {
            assert_eq!(refusal(source), None, "{source}");
        }
        let greek = r"\alpha\beta\,\quad".repeat(200);
        assert_eq!(refusal(&greek), None);
        assert_eq!(refusal(&r"\sqrt x".repeat(300)), None);
        let mut macros = String::new();
        for first in 'a'..='z' {
            for second in 'a'..='e' {
                crate::common::append(
                    &mut macros,
                    format_args!("\\newcommand{{\\m{first}{second}}}[1]{{\\mathbf{{#1}}}}"),
                );
            }
        }
        assert_eq!(refusal(&macros), None);
        assert_eq!(refusal(r"\relax x\def\R{\mathbb R\relax}\R"), None);
    }

    // RC-MATH-PREVIEW-1.5: a color a macro may still change is refused beside a character
    // outside ASCII, which the parser would cut.
    #[test]
    fn colors_a_macro_may_change_are_refused() {
        for source in [
            "\\def\\c#1{\\color{#1}}\\c{#aé123}",
            "\\def\\v#1.{\\color{#1234}}\\v#é.",
            "\\def\\v#1{\\fcolorbox{red}{#1}{x}}\\v{é}",
            "\\let\\x\\color{red}\\x{\\y é}",
            "\\futurelet\\x b\\color{red}\\x{é}",
            "\\def\\h{\\color}\\h{é}",
        ] {
            assert!(refusal(source).is_some(), "{source}");
        }
    }
}
