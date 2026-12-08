import "report-contract" as contract {search:"./"};

def bug_map: map({(.id | tostring): .}) | add // {};
($fields | unique | sort) as $canonical_fields |
if ($canonical_fields | index("id")) == null then
  error("report fields must include id") else . end |
contract::require_rows(.data; $canonical_fields) as $rows |
{
  format_version: 1,
  created_at: $created_at,
  server: $server,
  scope_label: $scope_label,
  scope_fingerprint: $scope_fingerprint,
  fields: $canonical_fields,
  rules: ($rules |
    if (.terminal_statuses | type) == "array" then .terminal_statuses |= (unique | sort)
    else . end),
  bugs: ($rows | bug_map),
  limitations: []
} | contract::require_snapshot(.)
