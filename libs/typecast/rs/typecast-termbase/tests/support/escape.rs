pub const ESCAPE_CASES: [(char, &str); 5] = [
    ('\n', "~n"),
    ('\r', "~r"),
    ('\u{7}', "~a"),
    ('\u{1b}', "~e"),
    ('~', "~t"),
];
