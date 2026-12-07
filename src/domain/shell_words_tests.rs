use super::*;

fn word(text: &str) -> Token {
    Token::Word(text.into())
}

fn redirect(operator: &str) -> Token {
    Token::Redirect(operator.into())
}

#[test]
fn quotes_and_escapes_join_into_1_word() {
    let split = tokens(r#"grep -E '^(a|b) x' "my file" a\ b"#);

    assert_eq!(
        split,
        [word("grep"), word("-E"), word("^(a|b) x"), word("my file"), word("a b")]
    );
    assert_eq!(tokens(r#"echo "" x"#), [word("echo"), word(""), word("x")]);
    assert_eq!(tokens(r#"echo "a \"b\" \x""#), [word("echo"), word(r#"a "b" \x"#)]);
}

#[test]
fn operators_split_the_command() {
    let split = tokens("a && b || c | d; e & f\ng (h)");

    let separators = split.iter().filter(|token| **token == Token::Separator).count();

    assert_eq!(separators, 8);
    assert_eq!(tokens("a # b > c"), [word("a")]);
    assert_eq!(tokens("a#b"), [word("a#b")]);
}

#[test]
fn redirects_carry_their_descriptor() {
    let split = tokens("job >out 2>&1 1>>a &>b &>>c <in >|d");

    assert_eq!(
        split,
        [
            word("job"),
            redirect(">"),
            word("out"),
            redirect("2>&"),
            word("1"),
            redirect("1>>"),
            word("a"),
            redirect("&>"),
            word("b"),
            redirect("&>>"),
            word("c"),
            redirect("<"),
            word("in"),
            redirect(">|"),
            word("d"),
        ]
    );
    assert_eq!(
        tokens("echo a2>x"),
        [word("echo"), word("a2"), redirect(">"), word("x")]
    );
}

#[test]
fn a_variable_the_command_sets_expands() {
    let split = tokens(r#"S="/tmp/a b"; export T=t; job "$S/x" ${T}.log '$S' $S"#);

    assert_eq!(
        split[5..],
        [
            word("job"),
            word("/tmp/a b/x"),
            word("t.log"),
            word("$S"),
            word("/tmp/a b")
        ]
    );

    // set later, only an argument, a special one, unknown: as it is
    assert_eq!(tokens("echo $S; S=1")[1], word("$S"));
    assert_eq!(tokens("echo S=1 $S")[2], word("$S"));
    assert_eq!(tokens("echo $? ${#S} $(pwd)")[1..3], [word("$?"), word("${#S}")]);
    assert_eq!(tokens("echo $HOME/x ${S")[1..], [word("$HOME/x"), word("${S")]);
}
