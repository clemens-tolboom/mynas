use mynas_core::installation::Installation;
use std::cmp::Ordering;
use std::io::{self, IsTerminal, Write};

fn render(status: &Installation, version: &str, color: bool) -> String {
    let line = format!("MyNas {version} · {}", status.description());
    if !color {
        return line;
    }
    let code = match status {
        Installation::Installed => "32",
        Installation::Other {
            order: Ordering::Less | Ordering::Greater,
            ..
        } => "31",
        _ => "38;5;208",
    };
    format!("\x1b[{code}m●\x1b[0m {line}")
}

pub fn show() {
    if !io::stderr().is_terminal() {
        return;
    }
    let version = env!("CARGO_PKG_VERSION");
    let status = Installation::current(version);
    let color =
        std::env::var_os("NO_COLOR").is_none() && std::env::var("TERM").as_deref() != Ok("dumb");
    // A closed diagnostic stream must not change the command's result.
    let _ = writeln!(io::stderr(), "{}", render(&status, version, color));
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn terminal_colors_and_plain_text() {
        for (status, code) in [
            (Installation::Installed, "32"),
            (Installation::Missing, "38;5;208"),
            (
                Installation::Other {
                    order: Ordering::Equal,
                    installed: "1.0.0".into(),
                },
                "38;5;208",
            ),
            (
                Installation::Other {
                    order: Ordering::Less,
                    installed: "1.0.1".into(),
                },
                "31",
            ),
            (
                Installation::Other {
                    order: Ordering::Greater,
                    installed: "0.9.9".into(),
                },
                "31",
            ),
        ] {
            let plain = render(&status, "1.0.0", false);
            assert!(!plain.contains('\x1b'));
            assert_eq!(
                render(&status, "1.0.0", true),
                format!("\x1b[{code}m●\x1b[0m {plain}")
            );
        }
    }
}
