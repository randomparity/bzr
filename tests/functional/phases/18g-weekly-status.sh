# 18g-weekly-status
# shellcheck shell=bash
set -euo pipefail

test_begin "installed-weekly-validation-exits" "Installed weekly validation exits"
if sh "$REPO_ROOT/content/skills/bzr-weekly-status/tests/validation-exits.sh" \
  "$FUNC_CONFIG_DIR/skills-project/.agents/skills/bzr-weekly-status"; then
  test_pass
else
  test_fail "weekly validation returned an unexpected status"
fi
