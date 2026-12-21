//! A shell command as the shell splits it: words, separators and redirects, with the variables
//! the command sets itself expanded.
use std::collections::HashMap;
use std::iter::Peekable;
use std::str::Chars;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Token {
    Word(String),
    /// `;`, `|`, `||`, `&&`, `&`, a new line, `(` or `)`: the end of a simple command.
    Separator,
    /// A redirect operator with its file descriptor (`>`, `2>`, `&>>`, `2>&`): the next word
    /// is its file (or, after `>&`, a descriptor).
    Redirect(String),
}

/// The tokens of COMMAND. `$NAME` and `${NAME}` of a variable the command assigns before
/// (`S=…;`, `export S=…`) expand to its value. Any other `$` stays: only the shell knows it.
pub(crate) fn tokens(command: &str) -> Vec<Token> {
    let mut lexer = Lexer {
        chars: command.chars().peekable(),
        variables: HashMap::new(),
        tokens: Vec::new(),
        word: String::new(),
        begun: false,
        command_start: true,
    };

    while let Some(character) = lexer.chars.next() {
        lexer.unquoted(character);
    }

    lexer.finish_word();
    lexer.tokens
}

struct Lexer<'a> {
    chars: Peekable<Chars<'a>>,
    variables: HashMap<String, String>,
    tokens: Vec<Token>,
    word: String,
    /// The word has begun: `""` is a word too.
    begun: bool,
    /// 0 word yet in this simple command (or only `export`): a `NAME=value` word assigns.
    command_start: bool,
}

impl Lexer<'_> {
    fn unquoted(&mut self, character: char) {
        match character {
            '\'' => self.single_quoted(),
            '"' => self.double_quoted(),
            '\\' => self.escaped(),
            '$' => self.variable(),
            '#' if !self.begun => self.comment(),
            '>' | '<' => self.redirect(character),
            '|' => {
                self.chars.next_if_eq(&'|');
                self.separator();
            }
            '&' => self.ampersand(),
            ';' | '\n' | '(' | ')' => self.separator(),
            _ if character.is_whitespace() => self.finish_word(),
            _ => self.push(character),
        }
    }

    fn push(&mut self, character: char) {
        self.word.push(character);
        self.begun = true;
    }

    fn single_quoted(&mut self) {
        self.begun = true;

        let text: String = self.chars.by_ref().take_while(|character| *character != '\'').collect();

        self.word.push_str(&text);
    }

    fn double_quoted(&mut self) {
        self.begun = true;

        while let Some(character) = self.chars.next() {
            match character {
                '"' => return,
                '$' => self.variable(),
                '\\' => self.escaped_in_quotes(),
                _ => self.word.push(character),
            }
        }
    }

    /// `\` in `"…"`: only `$`, `"`, `\` and `` ` `` lose it.
    fn escaped_in_quotes(&mut self) {
        let escaped = self.chars.next_if(|next| matches!(next, '$' | '"' | '\\' | '`'));

        self.word.push(escaped.unwrap_or('\\'));
    }

    /// `\` before a line break joins the lines.
    fn escaped(&mut self) {
        if let Some(character) = self.chars.next().filter(|character| *character != '\n') {
            self.push(character);
        }
    }

    fn comment(&mut self) {
        while self.chars.next_if(|next| *next != '\n').is_some() {}
    }

    /// `$NAME` or `${NAME}`: its value when the command set it, else the text as it is.
    fn variable(&mut self) {
        let braced = self.chars.next_if_eq(&'{').is_some();
        let mut name = String::new();

        while let Some(character) = self.chars.next_if(|next| next.is_ascii_alphanumeric() || *next == '_') {
            name.push(character);
        }

        let closed = braced && self.chars.next_if_eq(&'}').is_some();

        let text = match self.variables.get(&name) {
            Some(value) if !name.is_empty() && braced == closed => value.clone(),
            _ if braced => format!("${{{name}{}", if closed { "}" } else { "" }),
            _ => format!("${name}"),
        };

        self.word.push_str(&text);
        self.begun = true;
    }

    /// `>`, `>>`, `>|`, `<`, `>&` with the descriptor the word so far names (`2>`).
    fn redirect(&mut self, character: char) {
        let descriptor = !self.word.is_empty() && self.word.chars().all(|digit| digit.is_ascii_digit());

        let mut operator = if descriptor {
            std::mem::take(&mut self.word)
        } else {
            String::new()
        };

        if descriptor {
            self.begun = false;
        }

        self.finish_word();
        operator.push(character);

        if let Some(next) = self.chars.next_if(|next| matches!(next, '>' | '&' | '|')) {
            operator.push(next);
        }

        self.tokens.push(Token::Redirect(operator));
    }

    /// `&&`, `&` (background) or `&>` / `&>>` (stdout and stderr).
    fn ampersand(&mut self) {
        if self.chars.next_if_eq(&'>').is_none() {
            self.chars.next_if_eq(&'&');
            self.separator();
            return;
        }

        self.finish_word();

        let operator = if self.chars.next_if_eq(&'>').is_some() {
            "&>>"
        } else {
            "&>"
        };

        self.tokens.push(Token::Redirect(operator.into()));
    }

    fn separator(&mut self) {
        self.finish_word();
        self.tokens.push(Token::Separator);
        self.command_start = true;
    }

    fn finish_word(&mut self) {
        if !std::mem::take(&mut self.begun) {
            return;
        }

        let word = std::mem::take(&mut self.word);
        let redirected = matches!(self.tokens.last(), Some(Token::Redirect(_)));

        if self.command_start && !redirected {
            self.command_start = word == "export" || self.assign(&word);
        }

        self.tokens.push(Token::Word(word));
    }

    /// WORD `NAME=value`: the command sets NAME. True: an assignment.
    fn assign(&mut self, word: &str) -> bool {
        let Some((name, value)) = word.split_once('=') else {
            return false;
        };

        let valid = name
            .chars()
            .next()
            .is_some_and(|first| first.is_ascii_alphabetic() || first == '_')
            && name
                .chars()
                .all(|letter| letter.is_ascii_alphanumeric() || letter == '_');

        if valid {
            self.variables.insert(name.to_string(), value.to_string());
        }

        valid
    }
}

#[cfg(test)]
#[path = "shell_words_tests.rs"]
mod tests;
