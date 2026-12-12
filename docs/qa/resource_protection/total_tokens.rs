use ruff_python_ast::token::TokenKind::*;
use ruff_python_parser::{Mode, lexer::lex};
fn main() {
    for path in std::env::args().skip(1) {
        let source = std::fs::read_to_string(path).unwrap();
        let mut lexer = lex(&source, Mode::Module);
        let mut count = 0usize;
        loop {
            match lexer.next_token() {
                EndOfFile => break,
                Comment | NonLogicalNewline | Indent | Dedent | Newline => (),
                _ => count += 1,
            }
        }
        println!("{count}");
    }
}
