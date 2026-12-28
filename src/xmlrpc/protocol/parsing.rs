//! XML-RPC response parsing.

use std::collections::BTreeMap;

use quick_xml::escape::resolve_predefined_entity;
use quick_xml::events::{BytesRef, Event};
use quick_xml::Reader;

use crate::error::{BzrError, Result};
use crate::xmlrpc::protocol::fault::fault_to_error;
use crate::xmlrpc::protocol::Value;

// Value depth counts recursive children, not the XML envelope or container wrappers.
const MAX_XMLRPC_DEPTH: usize = 128;

/// Convert an XML parse error to a `BzrError::XmlRpc`.
fn xml_parse_err(e: &quick_xml::Error) -> BzrError {
    BzrError::XmlRpc(format!("XML parse error: {e}"))
}

/// Return an `Err(BzrError::XmlRpc)` for unexpected EOF with context.
fn unexpected_eof(context: &str) -> BzrError {
    BzrError::XmlRpc(format!("unexpected EOF {context}"))
}

/// Read the next XML event, converting parse errors and EOF to `BzrError`.
fn next_event<'a>(reader: &mut Reader<&'a [u8]>, context: &str) -> Result<Event<'a>> {
    match reader.read_event() {
        Ok(Event::Eof) => Err(unexpected_eof(context)),
        Err(e) => Err(xml_parse_err(&e)),
        Ok(event) => Ok(event),
    }
}

/// Resolve an entity reference event (`&name;` or `&#decimal;`/`&#xhex;`)
/// to its replacement text.
///
/// quick-xml 0.42 emits entity references as separate `Event::GeneralRef`
/// events instead of leaving them inside text events, so text content no
/// longer contains escapes to unescape.
fn resolve_entity_ref(reference: &BytesRef) -> Result<String> {
    if reference.is_char_ref() {
        let ch = reference
            .resolve_char_ref()
            .map_err(|err| BzrError::XmlRpc(format!("XML character reference error: {err}")))?
            .ok_or_else(|| BzrError::XmlRpc("empty character reference".into()))?;
        Ok(ch.to_string())
    } else {
        resolve_predefined_entity(reference)
            .map(str::to_owned)
            .ok_or_else(|| BzrError::XmlRpc(format!("unknown entity '&{};'", reference.as_ref())))
    }
}

fn formatting(event: &Event<'_>) -> bool {
    matches!(event, Event::Comment(_) | Event::PI(_))
        || matches!(event, Event::Text(text) if text.as_ref().trim().is_empty())
}

fn unexpected(context: &str) -> BzrError {
    BzrError::XmlRpc(format!("unexpected XML-RPC content in {context}"))
}

fn structural_event<'a>(reader: &mut Reader<&'a [u8]>) -> Result<Event<'a>> {
    loop {
        let event = reader.read_event().map_err(|e| xml_parse_err(&e))?;
        if !formatting(&event) {
            return Ok(event);
        }
    }
}

fn expect_start(reader: &mut Reader<&[u8]>, tag: &str) -> Result<()> {
    match structural_event(reader)? {
        Event::Start(e) if e.name().as_ref() == tag => Ok(()),
        _ => Err(unexpected(tag)),
    }
}

fn expect_end(reader: &mut Reader<&[u8]>, tag: &str) -> Result<()> {
    match structural_event(reader)? {
        Event::End(e) if e.name().as_ref() == tag => Ok(()),
        _ => Err(unexpected(tag)),
    }
}

/// For reads where skipping malformed data could turn an incomplete reply into
/// an empty result, require a single complete value and unambiguous containers.
pub(super) fn parse_complete_response<const BARE_ARRAYS: bool>(xml: &str) -> Result<Value> {
    let mut reader = Reader::from_str(xml);
    reader.config_mut().expand_empty_elements = true;
    match structural_event(&mut reader)? {
        Event::Decl(_) => expect_start(&mut reader, "methodResponse")?,
        Event::Start(e) if e.name().as_ref() == "methodResponse" => {}
        _ => return Err(unexpected("methodResponse")),
    }
    let fault = match structural_event(&mut reader)? {
        Event::Start(e) if e.name().as_ref() == "fault" => true,
        Event::Start(e) if e.name().as_ref() == "params" => {
            expect_start(&mut reader, "param")?;
            false
        }
        _ => return Err(unexpected("methodResponse")),
    };
    expect_start(&mut reader, "value")?;
    let value = parse_value_content::<true, BARE_ARRAYS>(&mut reader, 0)?;
    if fault {
        expect_end(&mut reader, "fault")?;
    } else {
        expect_end(&mut reader, "param")?;
        expect_end(&mut reader, "params")?;
    }
    expect_end(&mut reader, "methodResponse")?;
    if !matches!(structural_event(&mut reader)?, Event::Eof) {
        return Err(unexpected("response trailer"));
    }
    if fault {
        Err(fault_to_error(&value))
    } else {
        Ok(value)
    }
}

/// Parse an XML-RPC method response body.
///
/// Returns the first `<param>` value on success, or maps a fault response
/// to `BzrError::XmlRpc`.
pub fn parse_response(xml: &str) -> Result<Value> {
    let mut reader = Reader::from_str(xml);
    // Trimming is done by `read_text_content` instead: the reader's own
    // trim_text(true) would strip whitespace around `Event::GeneralRef`
    // events, which quick-xml 0.42 emits for every `&...;` entity, corrupting
    // text such as `Tom &amp; Jerry` into `Tom&Jerry`.
    reader.config_mut().trim_text(false);
    // Emit self-closing tags (`<value/>`, `<struct/>`, `<array/>`, which
    // Bugzilla returns for empty/null fields) as a Start+End pair so the
    // Start/End-based parsers below handle them uniformly.
    reader.config_mut().expand_empty_elements = true;

    loop {
        match next_event(&mut reader, "looking for methodResponse")? {
            Event::Start(ref e) if e.name().as_ref() == "methodResponse" => break,
            _ => {}
        }
    }

    loop {
        match next_event(&mut reader, "in methodResponse")? {
            Event::Start(ref e) if e.name().as_ref() == "fault" => {
                let value = parse_value(&mut reader, 0)?;
                return Err(fault_to_error(&value));
            }
            Event::Start(ref e) if e.name().as_ref() == "params" => {
                return parse_first_param(&mut reader);
            }
            _ => {}
        }
    }
}

fn parse_first_param(reader: &mut Reader<&[u8]>) -> Result<Value> {
    loop {
        match next_event(reader, "in params")? {
            Event::Start(ref e) if e.name().as_ref() == "param" => {
                return parse_value(reader, 0);
            }
            Event::End(ref e) if e.name().as_ref() == "params" => {
                return Err(BzrError::XmlRpc("empty params in response".into()));
            }
            _ => {}
        }
    }
}

/// Parse a `<value>` element. Advances the reader past the closing `</value>`.
fn parse_value(reader: &mut Reader<&[u8]>, depth: usize) -> Result<Value> {
    loop {
        match next_event(reader, "looking for value")? {
            Event::Start(ref e) if e.name().as_ref() == "value" => break,
            _ => {}
        }
    }

    parse_value_content::<false, true>(reader, depth)
}

/// True iff `name` is the `</value>` end-tag.
///
/// Extracted so the always-true / inverted-`==` mutations on the empty-value
/// detection arm in `parse_value_content` are referenced by a stable name in
/// `.cargo/mutants.toml`. The `with false` mutation IS catchable (and remains
/// in the test set); only the equivalent ones are skipped.
fn is_value_end(name: &str) -> bool {
    name == "value"
}

/// Parse the content inside a `<value>` element (after the opening tag).
fn parse_value_content<const COMPLETE: bool, const BARE_ARRAYS: bool>(
    reader: &mut Reader<&[u8]>,
    depth: usize,
) -> Result<Value> {
    if depth > MAX_XMLRPC_DEPTH {
        return Err(BzrError::XmlRpc(format!(
            "XML-RPC nesting depth exceeded maximum ({MAX_XMLRPC_DEPTH})"
        )));
    }
    let mut bare = String::new();
    loop {
        match next_event(reader, "in value")? {
            Event::Start(_) if !bare.trim().is_empty() => return Err(unexpected("value")),
            Event::Start(ref e) => {
                let tag = e.name();
                let tag_name = tag.as_ref();
                let value = match tag_name {
                    "string" => Value::String(read_text::<COMPLETE>(reader, "string")?),
                    "int" | "i4" => {
                        let text = read_text::<COMPLETE>(reader, tag_name)?;
                        let n = text.parse::<i64>().map_err(|e| {
                            BzrError::XmlRpc(format!("invalid integer '{text}': {e}"))
                        })?;
                        Value::Int(n)
                    }
                    "boolean" => {
                        let text = read_text::<COMPLETE>(reader, "boolean")?;
                        if text == "1" || text.eq_ignore_ascii_case("true") {
                            Value::Bool(true)
                        } else if text == "0" || text.eq_ignore_ascii_case("false") {
                            Value::Bool(false)
                        } else {
                            return Err(BzrError::XmlRpc("invalid XML-RPC boolean".into()));
                        }
                    }
                    "double" => {
                        let text = read_text::<COMPLETE>(reader, "double")?;
                        let d = text.parse::<f64>().map_err(|e| {
                            BzrError::XmlRpc(format!("invalid double '{text}': {e}"))
                        })?;
                        Value::Double(d)
                    }
                    "dateTime.iso8601" => {
                        Value::DateTime(read_text::<COMPLETE>(reader, "dateTime.iso8601")?)
                    }
                    "base64" => {
                        let text = read_text::<COMPLETE>(reader, "base64")?;
                        let bytes = base64::Engine::decode(
                            &base64::engine::general_purpose::STANDARD,
                            &text,
                        )
                        .map_err(|e| BzrError::XmlRpc(format!("invalid base64: {e}")))?;
                        Value::Base64(bytes)
                    }
                    "array" => parse_array::<COMPLETE, BARE_ARRAYS>(reader, depth)?,
                    "struct" => parse_struct::<COMPLETE, BARE_ARRAYS>(reader, depth)?,
                    other => {
                        return Err(BzrError::XmlRpc(format!("unknown value type: {other}")));
                    }
                };
                // Read closing </value>
                skip_to_end::<COMPLETE>(reader, "value")?;
                return Ok(value);
            }
            // Whitespace before a type tag is formatting. In an untyped string it is data.
            Event::Text(e) if COMPLETE => bare.push_str(e.as_ref()),
            Event::CData(e) if COMPLETE => bare.push_str(e.as_ref()),
            Event::GeneralRef(e) if COMPLETE => bare.push_str(&resolve_entity_ref(&e)?),
            // Bare text inside <value> without a type tag → treat as string.
            // Entity references arrive as `Event::GeneralRef` events in
            // quick-xml 0.42; the already-consumed content event is seeded
            // into `read_text_content` as `Some(...)`. Whitespace-only text
            // is formatting (quick-xml 0.41's text trimming dropped it).
            Event::Text(ref e) => {
                if e.as_ref().trim().is_empty() {
                    continue;
                }
                let text =
                    read_text_content(reader, "value", Some((false, e.as_ref().to_string())))?;
                return Ok(Value::String(text));
            }
            Event::GeneralRef(ref e) => {
                let text =
                    read_text_content(reader, "value", Some((true, resolve_entity_ref(e)?)))?;
                return Ok(Value::String(text));
            }
            // Empty `<value></value>` → empty string.
            Event::End(ref e) if is_value_end(e.name().as_ref()) => {
                return Ok(Value::String(bare));
            }
            event if COMPLETE && !formatting(&event) => return Err(unexpected("value")),
            _ => {}
        }
    }
}

/// Complete responses preserve member names and string data across markup.
/// Trimming a name would silently turn a different field into a requested one.
fn read_text<const COMPLETE: bool>(reader: &mut Reader<&[u8]>, tag: &str) -> Result<String> {
    if !COMPLETE {
        return read_text_content(reader, tag, None);
    }
    let mut text = String::new();
    loop {
        match next_event(reader, tag)? {
            Event::Text(e) => text.push_str(e.as_ref()),
            Event::CData(e) => text.push_str(e.as_ref()),
            Event::GeneralRef(e) => text.push_str(&resolve_entity_ref(&e)?),
            Event::End(e) if e.name().as_ref() == tag => return Ok(text),
            Event::Comment(_) | Event::PI(_) => {}
            _ => return Err(unexpected(tag)),
        }
    }
}

/// Accumulate the text content of the current element into a `String`,
/// stopping at `</{end_tag}>` (which is consumed).
///
/// `first` carries the first content event's piece when the caller has
/// already consumed it (bare `<value>` text): `Some((true, ...))` for an
/// entity reference replacement, `Some((false, ...))` for raw text.
///
/// Whitespace handling mirrors the trimming quick-xml 0.41 applied to each
/// text event: leading/trailing formatting whitespace at markup boundaries
/// is trimmed, but whitespace adjacent to an entity reference is content
/// and is preserved (0.42 splits `&...;` into separate `GeneralRef`
/// events, so the reader-level `trim_text(true)` would otherwise conjoin
/// `Tom &amp; Jerry` into `Tom&amp;Jerry`).
pub(crate) fn read_text_content(
    reader: &mut Reader<&[u8]>,
    end_tag: &str,
    first: Option<(bool, String)>,
) -> Result<String> {
    let mut text = String::new();
    // `pending` holds the most recent text piece. Its trailing whitespace
    // can only be trimmed once the next event is known: a `GeneralRef`
    // means the whitespace is content, while a markup boundary means it is
    // formatting.
    let mut pending: Option<String>;
    // True when nothing has been emitted since the last markup boundary;
    // leading whitespace of the next text piece is then formatting and
    // trimmed.
    let mut at_start;
    match first {
        Some((true, piece)) => {
            text.push_str(&piece);
            pending = None;
            at_start = false;
        }
        Some((false, piece)) => {
            pending = Some(piece.trim_start().to_string());
            at_start = false;
        }
        None => {
            pending = None;
            at_start = true;
        }
    }
    let context = format!("reading <{end_tag}>");
    loop {
        match next_event(reader, &context)? {
            Event::Text(ref e) => {
                let piece = if at_start {
                    e.as_ref().trim_start()
                } else {
                    e.as_ref()
                };
                if let Some(p) = pending.take() {
                    text.push_str(&p);
                }
                pending = Some(piece.to_string());
                at_start = false;
            }
            Event::GeneralRef(ref e) => {
                if let Some(p) = pending.take() {
                    // A ref follows, so the pending text's trailing
                    // whitespace is content; keep it intact.
                    text.push_str(&p);
                }
                text.push_str(&resolve_entity_ref(e)?);
                at_start = false;
            }
            Event::CData(ref e) => {
                if let Some(p) = pending.take() {
                    text.push_str(p.trim_end());
                }
                text.push_str(e.as_ref());
                at_start = true;
            }
            Event::End(ref e) if e.name().as_ref() == end_tag => {
                if let Some(p) = pending.take() {
                    text.push_str(p.trim_end());
                }
                return Ok(text);
            }
            // Any other markup is a boundary for both trims.
            _ => {
                if let Some(p) = pending.take() {
                    text.push_str(p.trim_end());
                }
                at_start = true;
            }
        }
    }
}

fn parse_array<const COMPLETE: bool, const BARE_ARRAYS: bool>(
    reader: &mut Reader<&[u8]>,
    depth: usize,
) -> Result<Value> {
    // Expect <data>, then values, then </data>, then </array>
    let mut items = Vec::new();

    // Find <data>
    loop {
        match next_event(reader, "in array")? {
            Event::Start(ref e) if e.name().as_ref() == "data" => break,
            Event::End(ref e) if BARE_ARRAYS && e.name().as_ref() == "array" => {
                return Ok(Value::Array(items));
            }
            event if COMPLETE && !formatting(&event) => return Err(unexpected("array")),
            _ => {}
        }
    }

    // Read values until </data>
    loop {
        match next_event(reader, "in array data")? {
            Event::Start(ref e) if e.name().as_ref() == "value" => {
                items.push(parse_value_content::<COMPLETE, BARE_ARRAYS>(
                    reader,
                    depth + 1,
                )?);
            }
            Event::End(ref e) if e.name().as_ref() == "data" => break,
            event if COMPLETE && !formatting(&event) => return Err(unexpected("array data")),
            _ => {}
        }
    }

    // Read closing </array>
    skip_to_end::<COMPLETE>(reader, "array")?;
    Ok(Value::Array(items))
}

fn parse_struct<const COMPLETE: bool, const BARE_ARRAYS: bool>(
    reader: &mut Reader<&[u8]>,
    depth: usize,
) -> Result<Value> {
    let mut members = BTreeMap::new();

    loop {
        match next_event(reader, "in struct")? {
            Event::Start(ref e) if e.name().as_ref() == "member" => {
                let (name, value) = parse_member::<COMPLETE, BARE_ARRAYS>(reader, depth)?;
                if members.insert(name, value).is_some() && COMPLETE {
                    return Err(BzrError::XmlRpc("duplicate XML-RPC struct member".into()));
                }
            }
            Event::End(ref e) if e.name().as_ref() == "struct" => {
                return Ok(Value::Struct(members));
            }
            event if COMPLETE && !formatting(&event) => return Err(unexpected("struct")),
            _ => {}
        }
    }
}

fn parse_member<const COMPLETE: bool, const BARE_ARRAYS: bool>(
    reader: &mut Reader<&[u8]>,
    depth: usize,
) -> Result<(String, Value)> {
    if COMPLETE {
        expect_start(reader, "name")?;
        let name = read_text::<true>(reader, "name")?;
        expect_start(reader, "value")?;
        let value = parse_value_content::<true, BARE_ARRAYS>(reader, depth + 1)?;
        expect_end(reader, "member")?;
        return Ok((name, value));
    }
    let mut name = None;
    let mut value = None;

    loop {
        match next_event(reader, "in member")? {
            Event::Start(ref e) => {
                let tag = e.name();
                if tag.as_ref() == "name" {
                    name = Some(read_text::<COMPLETE>(reader, "name")?);
                } else if tag.as_ref() == "value" {
                    value = Some(parse_value_content::<COMPLETE, BARE_ARRAYS>(
                        reader,
                        depth + 1,
                    )?);
                }
            }
            Event::End(ref e) if e.name().as_ref() == "member" => {
                let n =
                    name.ok_or_else(|| BzrError::XmlRpc("struct member missing name".into()))?;
                let v = value.ok_or_else(|| {
                    BzrError::XmlRpc(format!("struct member '{n}' missing value"))
                })?;
                return Ok((n, v));
            }
            _ => {}
        }
    }
}

fn skip_to_end<const COMPLETE: bool>(reader: &mut Reader<&[u8]>, tag: &str) -> Result<()> {
    if COMPLETE {
        return expect_end(reader, tag);
    }
    let mut depth: u32 = 1;
    let context = format!("skipping to </{tag}>");
    loop {
        match next_event(reader, &context)? {
            Event::Start(ref e) if e.name().as_ref() == tag => depth += 1,
            Event::End(ref e) if e.name().as_ref() == tag => {
                depth -= 1;
                if depth == 0 {
                    return Ok(());
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
#[path = "parsing_tests.rs"]
mod tests;
