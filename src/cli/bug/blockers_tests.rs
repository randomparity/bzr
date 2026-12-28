#![expect(clippy::unwrap_used)]

use crate::cli::Cli;
use clap::Parser;

#[test]
fn blockers_limits_and_root_are_positive_and_bounded() {
    let parse = |args: &str| {
        Cli::try_parse_from(
            ["bzr", "bug", "blockers"]
                .into_iter()
                .chain(args.split_whitespace()),
        )
    };
    let crate::cli::Commands::Bug {
        action: crate::cli::BugAction::Blockers(args),
    } = parse("1").unwrap().command
    else {
        unreachable!()
    };
    assert_eq!((args.id, args.depth, args.max_bugs), (1, 5, 100));
    parse("1 --depth 10 --max-bugs 1").unwrap();
    for args in [
        "0",
        "abc",
        "9223372036854775808",
        "1 2",
        "1 --depth 0",
        "1 --depth 11",
        "1 --max-bugs 0",
        "1 --max-bugs 101",
    ] {
        assert!(parse(args).is_err(), "{args}");
    }
}
