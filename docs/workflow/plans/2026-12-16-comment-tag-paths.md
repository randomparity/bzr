# Comment-tag selector implementation (#1191)

BASE_BRANCH: main
Branch: feat/comment-tag-paths-1191
Expected implementation size: 65–130 changed lines (source, tests, phase, CLI docs).
Design denominator: 100 changed lines (S), from #1191 and live resource inspection.

## One Cast unit
1. Add synthetic request tests covering dots, empty, ordinary encoded queries;
   retain field tests covering empty/dots/aliases and alternate-route tests.
2. Observe the dot test fail against the existing fallback.
3. Limit the fallback to empty queries and propagate encode_rest_identifier errors.
4. Extend phase 15 for dot validation with both credential contexts; document input.
5. Run guards, commit, freeze HEAD, run functional-test and independent review.

## Verification inventory
- Dot validation: focused-test, comment_tests.rs dot-selector test. Expected red:
  HttpStatus instead of InputValidation and unexpected received request. Green:
  make test-one T=search_comment_tags.
- Ordinary and empty request preservation: focused-test, comment_tests.rs encoding
  and empty request cases; existing alternate-route test. Controlled violation:
  removing the empty branch rejects empty input; raw ordinary interpolation changes
  the expected encoded path. Green: make test-one T=comment_tag.
- Field preservation: focused-test, existing field_tests.rs invalid-name, encoded-name
  and alias cases. Green: make test-one T=get_field_values.
- CLI exit behavior: focused-test, tests/functional/phases/15-comments.sh dot cases;
  baseline dot fallback returns server error instead of exit 7. Green:
  make functional-test on the final commit.
- Documentation/design: task-test-not-applicable; human-readable input contract,
  no executable consumer. Review against implemented behavior.

No ownership transition, caller migration, new dependency or configuration.
No deferrals. Revert the commit to roll back; no persisted state changes.
