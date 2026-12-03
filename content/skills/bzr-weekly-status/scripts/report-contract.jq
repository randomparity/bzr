# Decode the complete raw file, including bytes a jq main-input parser can treat as EOF.
def parse_document:
  try fromjson catch error("invalid JSON document");

def one_document($values):
  if ($values | type) == "array" and ($values | length) == 1 then $values[0]
  else error("snapshot must contain exactly one object") end;

def field_name:
  type == "string" and
  test("^(id|summary|status|resolution|assigned_to|priority|severity|" +
       "target_milestone|deadline|last_change_time|whiteboard|" +
       "blocks|depends_on|cf_[A-Za-z0-9_]+)\\z");
def field_set:
  type == "array" and all(.[]; field_name) and (unique | length) == length;
def require_rows($rows; $fields):
  if (try ($fields | field_set and length > 0) catch false) and
     (try ($rows | type == "array" and all(.[];
       type == "object" and (keys | sort) == ($fields | sort) and
       (.id | type == "number" and floor == . and . >= 1)) and
       (map(.id) | unique | length) == length) catch false)
  then $rows else error("rows do not match declared fields") end;
def canonical_rules:
  if (.terminal_statuses | type) == "array" then .terminal_statuses |= sort else . end;
def valid_rules:
  type == "object" and
  (keys - ["stale_after_days", "terminal_statuses"] | length) == 0 and
  ((has("terminal_statuses") | not) or (.terminal_statuses | type == "array")) and
  all((.terminal_statuses // [])[]; type == "string" and length > 0) and
  (((.terminal_statuses // []) | unique | length) == ((.terminal_statuses // []) | length)) and
  ((has("stale_after_days") | not) or
    (.stale_after_days | type == "number" and . >= 1 and floor == .));
def rule_fields:
  [if ((.terminal_statuses // []) | length) > 0 then "status" else empty end,
   if .stale_after_days != null then "last_change_time" else empty end];
def valid_snapshot:
  .fields as $fields |
  type == "object" and
  (keys - ["bugs", "bzr_schema_version", "created_at", "fields", "format_version",
           "limitations", "rules", "scope_fingerprint", "scope_label", "server"] | length) == 0 and
  .format_version == 1 and
  (.created_at | type == "string" and
    test("^[0-9]{4}-[0-9]{2}-[0-9]{2}T[0-9]{2}:[0-9]{2}:[0-9]{2}Z$") and
    (fromdateiso8601 | todateiso8601) == .) and
  (.server | type == "string" and length > 0) and
  (.scope_label | type == "string" and length > 0) and
  (.scope_fingerprint | type == "string" and test("^[0-9a-f]{64}\\z")) and
  (.fields | field_set and length > 0) and
  (.rules | valid_rules) and
  (((.rules | rule_fields) - $fields) | length) == 0 and
  (.bzr_schema_version | type == "null" or type == "string") and
  (.bugs | type == "object") and
  (require_rows([.bugs[]]; $fields) | type == "array") and
  all(.bugs | to_entries[]; (.key | test("^[1-9][0-9]*$")) and
    (.value.id | tostring) == .key) and
  (.limitations | type == "array") and
  all(.limitations[]; type == "object" and (keys - ["id", "reason"] | length) == 0 and
    (.id | type == "null" or (type == "number" and floor == . and . >= 1)) and
    (.reason | type == "string" and length > 0)) and
  ([.. | objects | keys[] | ascii_downcase] |
    all(.[]; . != "api_key" and . != "bugzilla_api_key" and . != "token" and
      . != "password" and . != "comments" and . != "attachments"));
def require_snapshot($document):
  if (try ($document | valid_snapshot) catch false) then $document
  else error("invalid snapshot") end;
def require_fields($snapshot; $required):
  if (try ($required | field_set) catch false) and
     (($required - $snapshot.fields) | length) == 0
  then $snapshot else error("invalid required fields") end;
def unsupported_version:
  type == "object" and (.format_version | type == "number" and floor == . and . > 0 and . != 1);
def incompatibilities($old; $new; $required):
  if $old | unsupported_version then ["format_version"]
  else [if $old.server != $new.server then "server" else empty end,
    if $old.scope_fingerprint != $new.scope_fingerprint then "scope" else empty end,
    if ($old.rules | canonical_rules) != ($new.rules | canonical_rules) then "rules" else empty end,
    if (($required - $old.fields) | length) > 0 then "fields" else empty end] | unique | sort end;
