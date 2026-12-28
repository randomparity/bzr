#![expect(clippy::unwrap_used)]

use crate::xmlrpc::protocol::Value;

use super::parse_response;

#[test]
fn parse_success_response_with_struct() {
    let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
    <methodResponse>
      <params>
        <param>
          <value>
            <struct>
              <member>
                <name>bugs</name>
                <value>
                  <array>
                    <data>
                      <value>
                        <struct>
                          <member>
                            <name>id</name>
                            <value><int>12345</int></value>
                          </member>
                          <member>
                            <name>summary</name>
                            <value><string>Test bug</string></value>
                          </member>
                        </struct>
                      </value>
                    </data>
                  </array>
                </value>
              </member>
            </struct>
          </value>
        </param>
      </params>
    </methodResponse>"#;

    let result = parse_response(xml).unwrap();
    let top = result.as_struct().unwrap();
    let bugs = top.get("bugs").unwrap().as_array().unwrap();
    assert_eq!(bugs.len(), 1);
    let bug = bugs[0].as_struct().unwrap();
    assert_eq!(bug.get("id").unwrap().as_i64().unwrap(), 12345);
    assert_eq!(bug.get("summary").unwrap().as_str().unwrap(), "Test bug");
}

#[test]
fn parse_fault_response() {
    let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
    <methodResponse>
      <fault>
        <value>
          <struct>
            <member>
              <name>faultCode</name>
              <value><int>102</int></value>
            </member>
            <member>
              <name>faultString</name>
              <value><string>Access denied</string></value>
            </member>
          </struct>
        </value>
      </fault>
    </methodResponse>"#;

    let err = parse_response(xml).unwrap_err();
    let msg = err.to_string();
    assert!(msg.contains("102"), "should contain fault code: {msg}");
    assert!(
        msg.contains("Access denied"),
        "should contain fault message: {msg}"
    );
}

#[test]
fn parse_response_with_double_and_datetime() {
    let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
    <methodResponse>
      <params>
        <param>
          <value>
            <struct>
              <member>
                <name>score</name>
                <value><double>42.5</double></value>
              </member>
              <member>
                <name>when</name>
                <value><dateTime.iso8601>20250101T12:00:00</dateTime.iso8601></value>
              </member>
            </struct>
          </value>
        </param>
      </params>
    </methodResponse>"#;

    let result = parse_response(xml).unwrap();
    let s = result.as_struct().unwrap();
    let score = s.get("score").unwrap().as_f64().unwrap();
    assert!((score - 42.5).abs() < f64::EPSILON);
    assert_eq!(
        s.get("when").unwrap(),
        &Value::DateTime("20250101T12:00:00".into())
    );
}

#[test]
fn parse_bare_text_as_string() {
    let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
    <methodResponse>
      <params>
        <param>
          <value>hello world</value>
        </param>
      </params>
    </methodResponse>"#;

    let result = parse_response(xml).unwrap();
    assert_eq!(result.as_str().unwrap(), "hello world");
}

#[test]
fn parse_empty_struct() {
    let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
    <methodResponse>
      <params>
        <param>
          <value><struct></struct></value>
        </param>
      </params>
    </methodResponse>"#;

    let result = parse_response(xml).unwrap();
    let s = result.as_struct().unwrap();
    assert!(s.is_empty());
}

#[test]
fn parse_empty_array() {
    let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
    <methodResponse>
      <params>
        <param>
          <value><array><data></data></array></value>
        </param>
      </params>
    </methodResponse>"#;

    let result = parse_response(xml).unwrap();
    let a = result.as_array().unwrap();
    assert!(a.is_empty());
}

#[test]
fn parse_i4_type() {
    let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
    <methodResponse>
      <params>
        <param>
          <value><i4>42</i4></value>
        </param>
      </params>
    </methodResponse>"#;

    let result = parse_response(xml).unwrap();
    assert_eq!(result.as_i64().unwrap(), 42);
}

#[test]
fn parse_boolean_values() {
    let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
    <methodResponse>
      <params>
        <param>
          <value>
            <struct>
              <member>
                <name>yes</name>
                <value><boolean>1</boolean></value>
              </member>
              <member>
                <name>no</name>
                <value><boolean>0</boolean></value>
              </member>
            </struct>
          </value>
        </param>
      </params>
    </methodResponse>"#;

    let result = parse_response(xml).unwrap();
    let s = result.as_struct().unwrap();
    assert!(s.get("yes").unwrap().as_bool().unwrap());
    assert!(!s.get("no").unwrap().as_bool().unwrap());
}

#[test]
fn parse_base64_value() {
    let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
    <methodResponse>
      <params>
        <param>
          <value><base64>SGVsbG8=</base64></value>
        </param>
      </params>
    </methodResponse>"#;

    let result = parse_response(xml).unwrap();
    assert!(
        matches!(&result, Value::Base64(bytes) if bytes == b"Hello"),
        "expected Base64(Hello), got {result:?}"
    );
}

// CDATA sections inside text content must be appended to the accumulated
// string, not silently dropped.
#[test]
fn parse_string_with_cdata_section() {
    let xml = r#"<methodResponse><params><param><value>
        <string><![CDATA[contains <special> & "characters"]]></string>
    </value></param></params></methodResponse>"#;
    let result = parse_response(xml).unwrap();
    assert_eq!(
        result.as_str().unwrap(),
        r#"contains <special> & "characters""#
    );
}

// Entity references (named, decimal, and hex character references) inside a
// typed <string> must be resolved. quick-xml 0.42 emits them as separate
#[test]
fn parse_string_unescapes_entities() {
    let xml = r"<methodResponse><params><param><value>
        <string>Tom &amp; Jerry &lt;laugh&gt; &#34; &#x41;</string>
    </value></param></params></methodResponse>";
    let result = parse_response(xml).unwrap();
    assert_eq!(result.as_str().unwrap(), r#"Tom & Jerry <laugh> " A"#);
}

// Bare text inside <value> (no type tag) must resolve entity references too.
#[test]
fn parse_bare_text_unescapes_entities() {
    let xml = r"<methodResponse><params><param><value>R&amp;D &lt;ok&gt;</value></param></params></methodResponse>";
    let result = parse_response(xml).unwrap();
    assert_eq!(result.as_str().unwrap(), "R&D <ok>");
}

// A bare <value> made up entirely of an entity reference must not be
// mistaken for the empty-value case.
#[test]
fn parse_bare_entity_only_value_is_not_empty() {
    let xml =
        r"<methodResponse><params><param><value>&amp;</value></param></params></methodResponse>";
    let result = parse_response(xml).unwrap();
    assert_eq!(result.as_str().unwrap(), "&");
}

// Empty `<value></value>` is treated as an empty string.
#[test]
fn parse_empty_value_returns_empty_string() {
    let xml = r"<methodResponse><params><param><value></value></param></params></methodResponse>";
    let result = parse_response(xml).unwrap();
    assert_eq!(result.as_str().unwrap(), "");
}

// `<array></array>` with no `<data>` tag is an empty array.
#[test]
fn parse_array_without_data_tag_is_empty() {
    let xml = r"<methodResponse><params><param><value><array></array></value></param></params></methodResponse>";
    let result = parse_response(xml).unwrap();
    assert!(result.as_array().unwrap().is_empty());
}

// `<params></params>` with no `<param>` child must produce a specific
// "empty params" error, not an EOF error.
#[test]
fn parse_empty_params_errors_with_specific_message() {
    let xml = r"<methodResponse><params></params></methodResponse>";
    let err = parse_response(xml).unwrap_err();
    let msg = err.to_string();
    assert!(
        msg.contains("empty params"),
        "expected 'empty params' message, got: {msg}"
    );
}

// The methodResponse-finding loop must skip elements before
// <methodResponse> even if they look response-shaped.
#[test]
fn parse_response_skips_decoy_root_sibling() {
    let xml = r"<wrapper>
        <fakeResponse><params><param><value><string>decoy</string></value></param></params></fakeResponse>
        <methodResponse><params><param><value><string>real</string></value></param></params></methodResponse>
    </wrapper>";
    let result = parse_response(xml).unwrap();
    assert_eq!(result.as_str().unwrap(), "real");
}

// Inside <methodResponse>, the parser must skip non-fault/non-params
// elements rather than treating them as <params>.
#[test]
fn parse_response_skips_decoy_inside_method_response() {
    let xml = r"<methodResponse>
        <decoy><param><value><string>decoy</string></value></param></decoy>
        <params><param><value><string>real</string></value></param></params>
    </methodResponse>";
    let result = parse_response(xml).unwrap();
    assert_eq!(result.as_str().unwrap(), "real");
}

// Inside <params>, an unrelated start/end pair before <param> must not
// be treated as a param or as the end of params. The decoy carries its
// own value-shaped payload so the test fails closed if the param guard
// ever stops discriminating tag names.
#[test]
fn parse_first_param_skips_decoy_inside_params() {
    let xml = r"<methodResponse><params>
        <wrapper><value><string>decoy</string></value></wrapper>
        <param><value><string>real</string></value></param>
    </params></methodResponse>";
    let result = parse_response(xml).unwrap();
    assert_eq!(result.as_str().unwrap(), "real");
}

// Inside <param>, decoy elements before <value> must not be treated as
// the value.
#[test]
fn parse_value_skips_decoy_inside_param() {
    let xml = r"<methodResponse><params><param>
        <decoy>x</decoy>
        <value><string>real</string></value>
    </param></params></methodResponse>";
    let result = parse_response(xml).unwrap();
    assert_eq!(result.as_str().unwrap(), "real");
}

// Inside <array>, an unrelated start/end pair before <data> must not
// be treated as <data> or as the end of the array.
#[test]
fn parse_array_skips_decoy_before_data() {
    let xml = r"<methodResponse><params><param><value>
        <array>
            <wrapper><value><string>decoy</string></value></wrapper>
            <data><value><string>real</string></value></data>
        </array>
    </value></param></params></methodResponse>";
    let result = parse_response(xml).unwrap();
    let a = result.as_array().unwrap();
    assert_eq!(a.len(), 1);
    assert_eq!(a[0].as_str().unwrap(), "real");
}

// Inside <data>, decoy elements between values must not be treated as
// values, and unrelated end tags must not terminate the data loop early.
#[test]
fn parse_array_skips_decoy_inside_data() {
    let xml = r"<methodResponse><params><param><value>
        <array><data>
            <wrapper></wrapper>
            <value><string>real</string></value>
        </data></array>
    </value></param></params></methodResponse>";
    let result = parse_response(xml).unwrap();
    let a = result.as_array().unwrap();
    assert_eq!(a.len(), 1);
    assert_eq!(a[0].as_str().unwrap(), "real");
}

// A <decoy_member> looks structurally like a member but has the wrong
// tag name; the struct must produce no entries rather than parsing the
// decoy's contents as a member.
#[test]
fn parse_struct_skips_member_lookalike() {
    let xml = r"<methodResponse><params><param><value>
        <struct>
            <decoy_member><name>k</name><value><string>x</string></value></decoy_member>
        </struct>
    </value></param></params></methodResponse>";
    let result = parse_response(xml).unwrap();
    let s = result.as_struct().unwrap();
    assert!(s.is_empty(), "decoy_member should be skipped, got {s:?}");
}

// An unrelated end tag inside <struct> must not be treated as </struct>.
#[test]
fn parse_struct_does_not_terminate_on_unrelated_end_tag() {
    let xml = r"<methodResponse><params><param><value>
        <struct>
            <wrapper></wrapper>
            <member><name>k</name><value><string>v</string></value></member>
        </struct>
    </value></param></params></methodResponse>";
    let result = parse_response(xml).unwrap();
    let s = result.as_struct().unwrap();
    assert_eq!(s.get("k").unwrap().as_str().unwrap(), "v");
}

// An unrelated end tag inside <member> must not be treated as </member>.
#[test]
fn parse_member_does_not_terminate_on_unrelated_end_tag() {
    let xml = r"<methodResponse><params><param><value>
        <struct><member>
            <name>k</name>
            <wrapper></wrapper>
            <value><string>v</string></value>
        </member></struct>
    </value></param></params></methodResponse>";
    let result = parse_response(xml).unwrap();
    let s = result.as_struct().unwrap();
    assert_eq!(s.get("k").unwrap().as_str().unwrap(), "v");
}

// Unrelated end tags inside text content must not terminate
// read_text_content early.
#[test]
fn parse_string_continues_past_unrelated_end_tag() {
    let xml = r"<methodResponse><params><param><value>
        <string>before<wrapper></wrapper>after</string>
    </value></param></params></methodResponse>";
    let result = parse_response(xml).unwrap();
    let s = result.as_str().unwrap();
    assert!(
        s.contains("after"),
        "should keep reading past </wrapper>; got {s:?}"
    );
}

// ── self-closing (Event::Empty) elements ────────────────────────────

#[test]
fn parse_self_closing_value_is_empty_string() {
    let xml = r#"<?xml version="1.0"?>
    <methodResponse><params><param><value/></param></params></methodResponse>"#;
    assert_eq!(parse_response(xml).unwrap(), Value::String(String::new()));
}

#[test]
fn parse_self_closing_struct_is_empty_struct() {
    let xml = r#"<?xml version="1.0"?>
    <methodResponse><params><param><value><struct/></value></param></params></methodResponse>"#;
    let value = parse_response(xml).unwrap();
    assert!(
        matches!(value, Value::Struct(ref m) if m.is_empty()),
        "expected empty struct, got {value:?}"
    );
}

#[test]
fn parse_self_closing_array_is_empty_array() {
    let xml = r#"<?xml version="1.0"?>
    <methodResponse><params><param><value><array/></value></param></params></methodResponse>"#;
    let value = parse_response(xml).unwrap();
    assert!(
        matches!(value, Value::Array(ref v) if v.is_empty()),
        "expected empty array, got {value:?}"
    );
}

fn value_response(content: &str) -> String {
    format!(
        "<methodResponse><params><param><value>{content}</value></param></params></methodResponse>"
    )
}

#[test]
fn rejects_malformed_boolean_without_reflecting_text() {
    for text in ["2", "yes", "tru", "", " ", "-1", "10", "true false"] {
        let xml = value_response(&format!("<boolean>{text}</boolean>"));
        let result = parse_response(&xml).map_err(|error| error.to_string());
        assert_eq!(result, Err("XML-RPC error: invalid XML-RPC boolean".into()));
    }
}

#[test]
fn rejects_value_entry_after_depth_budget() {
    let mut reader = quick_xml::Reader::from_str("<value><int>7</int></value>");
    reader.read_event().unwrap();
    let result = super::parse_value_content::<false, true>(&mut reader, 129)
        .map_err(|error| error.to_string());
    assert_eq!(
        result,
        Err("XML-RPC error: XML-RPC nesting depth exceeded maximum (128)".into())
    );
}

#[test]
fn preserves_supported_boolean_spellings_and_text_normalization() {
    for (text, expected) in [
        ("1", true),
        ("0", false),
        ("true", true),
        ("false", false),
        ("TrUe", true),
        ("FaLsE", false),
        (" 1 ", true),
        (" false ", false),
        ("&#49;", true),
        ("&#x30;", false),
        ("<![CDATA[true]]>", true),
    ] {
        let xml = value_response(&format!("<boolean>{text}</boolean>"));
        assert_eq!(parse_response(&xml).unwrap(), Value::Bool(expected));
    }
}

fn nested_content(depth: usize, shape: &str, leaf: &str) -> String {
    let mut content = leaf.to_string();
    for level in 0..depth {
        content = if shape == "array" || (shape == "mixed" && level % 2 == 0) {
            format!("<array><data><value>{content}</value></data></array>")
        } else {
            format!("<struct><member><name>child</name><value>{content}</value></member></struct>")
        };
    }
    content
}

#[test]
fn accepts_value_depth_boundary_for_arrays_structs_and_mixed_values() {
    for shape in ["array", "struct", "mixed"] {
        let xml = value_response(&nested_content(128, shape, "<int>7</int>"));
        let value = parse_response(&xml).unwrap();
        let mut leaf = &value;
        for _ in 0..128 {
            leaf = if let Some([first, ..]) = leaf.as_array() {
                first
            } else {
                leaf.as_struct().unwrap().get("child").unwrap()
            };
        }
        assert_eq!(leaf, &Value::Int(7));
    }
}

#[test]
fn rejects_first_value_beyond_depth_boundary_including_empty_leaves() {
    for shape in ["array", "struct", "mixed"] {
        for leaf in ["<int>7</int>", "bare", "", "<array/>", "<struct/>"] {
            let xml = value_response(&nested_content(129, shape, leaf));
            let error = parse_response(&xml).unwrap_err();
            assert_eq!(
                error.to_string(),
                "XML-RPC error: XML-RPC nesting depth exceeded maximum (128)"
            );
        }
    }
}

#[test]
fn accepts_empty_value_forms_at_depth_boundary() {
    for leaf in ["", "<array/>", "<struct/>"] {
        let xml = value_response(&nested_content(128, "mixed", leaf));
        assert!(parse_response(&xml).is_ok());
    }
}

#[test]
fn sibling_values_have_independent_depth_budgets() {
    let child = nested_content(127, "mixed", "<boolean>1</boolean>");
    let xml = value_response(&format!(
        "<array><data><value>{child}</value><value>{child}</value></data></array>"
    ));
    let value = parse_response(&xml).unwrap();
    assert_eq!(value.as_array().unwrap().len(), 2);
}

#[test]
fn fault_values_use_the_same_depth_budget() {
    for shape in ["array", "struct", "mixed"] {
        let content = nested_content(129, shape, "<int>7</int>");
        let xml =
            format!("<methodResponse><fault><value>{content}</value></fault></methodResponse>");
        assert_eq!(
            parse_response(&xml).unwrap_err().to_string(),
            "XML-RPC error: XML-RPC nesting depth exceeded maximum (128)"
        );
    }
}

#[test]
fn nested_and_fault_booleans_propagate_validation_errors() {
    for shape in ["array", "struct", "mixed"] {
        let content = nested_content(2, shape, "<boolean/>");
        for xml in [
            value_response(&content),
            format!("<methodResponse><fault><value>{content}</value></fault></methodResponse>"),
        ] {
            assert_eq!(
                parse_response(&xml).unwrap_err().to_string(),
                "XML-RPC error: invalid XML-RPC boolean"
            );
        }
    }
}

#[test]
fn collision_evidence_bare_arrays_stay_invalid_for_other_complete_reads() {
    for bare in ["<array/>", "<array></array>"] {
        let xml = value_response(bare);
        assert!(super::parse_complete_response::<false>(&xml).is_err());
    }
}
