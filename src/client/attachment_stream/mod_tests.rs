#![expect(clippy::unwrap_used, clippy::panic)]

use std::io::Read;

use bytes::Bytes;

use super::{extract_source, Protocol, Source};

async fn read(
    input: &[u8],
    protocol: Protocol,
    chunk: usize,
    limit: u64,
) -> super::Result<super::Extracted> {
    let chunks = input.chunks(chunk).map(Bytes::copy_from_slice).collect();
    extract_source(Source::Chunks(chunks), protocol, limit).await
}

fn xml(data: &str) -> String {
    format!("<methodResponse><params><param><value><struct><member><name>data</name><value>{data}</value></member></struct></value></param></params></methodResponse>")
}

fn xml_marker(body: &str) -> String {
    use crate::xmlrpc::protocol::{parsing::parse_response, Value};
    let parsed = parse_response(body).unwrap();
    let Value::Struct(map) = parsed else {
        panic!("not a struct")
    };
    match &map["data"] {
        Value::Base64(bytes) => {
            base64::Engine::encode(&base64::engine::general_purpose::STANDARD, bytes)
        }
        Value::String(s) => s.clone(),
        other => panic!("unexpected data {other:?}"),
    }
}

#[tokio::test]
async fn attachment_stream_json_chunk_boundaries_and_candidate_selection() {
    let input = br#"{"attachments":[{"data":"QQ==","id":1},{"da\u0074a":"Q\u0067==","id":2}]}"#;
    for chunk in 1..=input.len() {
        let extracted = read(input, Protocol::Json, chunk, 1024).await.unwrap();
        let body: serde_json::Value = serde_json::from_str(&extracted.body).unwrap();
        let marker = body["attachments"][1]["data"].as_str().unwrap();
        let mut stream = extracted.select(Some(marker), 2).unwrap();
        assert_eq!(stream.limit(), 1);
        let mut bytes = Vec::new();
        stream.read_to_end(&mut bytes).unwrap();
        assert_eq!(bytes, b"B");
    }
}

#[tokio::test]
async fn attachment_stream_xml_chunk_boundaries_entities_cdata_and_strings() {
    for payload in [
        "<base64>Q&#81;==</base64>",
        "<string>QQ==</string>",
        "<base64><![CDATA[QQ==]]></base64>",
        "<![CDATA[QQ==]]>",
        "<!-- prefix -->QQ==",
        "QQ==",
        "<base64>\n QQ== \n</base64>",
    ] {
        let input = xml(payload);
        for chunk in 1..=input.len() {
            let extracted = read(input.as_bytes(), Protocol::Xml, chunk, 1024)
                .await
                .unwrap();
            let marker = xml_marker(&extracted.body);
            let mut stream = extracted.select(Some(&marker), 1).unwrap();
            let mut bytes = Vec::new();
            stream.read_to_end(&mut bytes).unwrap();
            assert_eq!(bytes, b"A", "chunk {chunk}, payload {payload}");
        }
    }
}

#[tokio::test]
async fn attachment_stream_skips_empty_chunks_at_every_boundary() {
    let json = br#"{"data":"QUJD"}"#.to_vec();
    let xml = xml("<base64>QUJD</base64>").into_bytes();
    for (input, protocol) in [(json, Protocol::Json), (xml, Protocol::Xml)] {
        let is_json = matches!(protocol, Protocol::Json);
        let mut chunks = std::collections::VecDeque::from([Bytes::new(), Bytes::new()]);
        for piece in input.chunks(3) {
            chunks.extend([Bytes::copy_from_slice(piece), Bytes::new()]);
        }
        chunks.push_back(Bytes::new());
        let extracted = extract_source(Source::Chunks(chunks), protocol, 1024)
            .await
            .unwrap();
        let marker = if is_json {
            let body: serde_json::Value = serde_json::from_str(&extracted.body).unwrap();
            body["data"].as_str().unwrap().to_owned()
        } else {
            xml_marker(&extracted.body)
        };
        let mut bytes = Vec::new();
        extracted
            .select(Some(&marker), 1)
            .unwrap()
            .read_to_end(&mut bytes)
            .unwrap();
        assert_eq!(bytes, b"ABC");
    }
}

#[tokio::test]
async fn attachment_stream_payload_can_exceed_metadata_limit() {
    for (input, protocol) in [
        (
            format!(r#"{{"data":"{}"}}"#, "QUFB".repeat(1024)),
            Protocol::Json,
        ),
        (
            xml(&format!("<base64>{}</base64>", "QUFB".repeat(1024))),
            Protocol::Xml,
        ),
    ] {
        let extracted = read(input.as_bytes(), protocol, 7, 512).await.unwrap();
        assert!(extracted.body.len() < 512);
        assert_eq!(extracted.file.metadata().unwrap().len(), 3072);
    }
}

#[tokio::test]
async fn attachment_stream_metadata_is_still_bounded() {
    for (input, protocol) in [
        (
            format!(r#"{{"message":"{}"}}"#, "a".repeat(200)),
            Protocol::Json,
        ),
        (
            xml(&format!("<string>{}</string>", "A".repeat(200)))
                .replace("<name>data", "<name>name"),
            Protocol::Xml,
        ),
    ] {
        assert!(matches!(
            read(input.as_bytes(), protocol, 1, 100).await,
            Err(crate::error::BzrError::ResponseTooLarge { .. })
        ));
    }
}

#[tokio::test]
async fn attachment_stream_invalid_base64_is_rejected_only_when_selected() {
    for encoded in ["A", "!!!!", "QQ==QQ==", "QR=="] {
        let input = format!(r#"{{"data":"{encoded}"}}"#);
        let extracted = read(input.as_bytes(), Protocol::Json, 1, 1024)
            .await
            .unwrap();
        let value: serde_json::Value = serde_json::from_str(&extracted.body).unwrap();
        assert!(extracted.select(value["data"].as_str(), 1).is_err());
    }
    let extracted = read(
        br#"[{"data":"!!!!"},{"data":"QQ=="}]"#,
        Protocol::Json,
        1,
        1024,
    )
    .await
    .unwrap();
    let value: serde_json::Value = serde_json::from_str(&extracted.body).unwrap();
    assert!(extracted.select(value[1]["data"].as_str(), 1).is_ok());
}

#[tokio::test]
async fn attachment_stream_rejects_truncated_or_malformed_framing() {
    for input in [
        r#"{"data":"QQ==""#,
        r#"{"data":"Q\x41=="}"#,
        r#"{"data":"QQ==","data":"Qg=="}"#,
    ] {
        assert!(read(input.as_bytes(), Protocol::Json, 1, 1024)
            .await
            .is_err());
    }
    let complete = xml("<base64>QQ==</base64>");
    for len in 0..complete.len() {
        assert!(
            read(&complete.as_bytes()[..len], Protocol::Xml, 1, 1024)
                .await
                .is_err(),
            "prefix {len}"
        );
    }
}

#[tokio::test]
async fn attachment_stream_ignores_fake_markup_and_decodes_empty_data() {
    for input in [xml("<base64/>"), xml("<string/>")] {
        let input = input.replace("<params>", "<!-- <base64>AAAA</base64> --><params>");
        let extracted = read(input.as_bytes(), Protocol::Xml, 1, 1024)
            .await
            .unwrap();
        let marker = xml_marker(&extracted.body);
        assert_eq!(extracted.select(Some(&marker), 1).unwrap().limit(), 0);
    }
}

#[tokio::test]
async fn attachment_stream_rejects_duplicate_xml_members() {
    let input = xml("<base64>QQ==</base64>").replace(
        "</struct>",
        "<member><name> data </name><value><base64>Qg==</base64></value></member></struct>",
    );
    assert!(read(input.as_bytes(), Protocol::Xml, 1, 1024)
        .await
        .is_err());
}

#[tokio::test]
async fn attachment_stream_rejects_xml_value_before_member_name() {
    let input = xml("<string>YnpyLXBheWxvYWQtMA==</string>")
        .replace("<member><name>data</name><value>", "<member><value>")
        .replace("</value></member>", "</value><name>data</name></member>");
    assert!(read(input.as_bytes(), Protocol::Xml, 1, 1024)
        .await
        .is_err());
}

#[tokio::test]
async fn attachment_stream_xml_markup_limit_keeps_size_error() {
    let mock = wiremock::MockServer::start().await;
    let input = xml(&format!("<base64><!--{}-->QQ==</base64>", "a".repeat(512)));
    wiremock::Mock::given(wiremock::matchers::method("GET"))
        .respond_with(wiremock::ResponseTemplate::new(200).set_body_string(input))
        .mount(&mock)
        .await;
    let response = reqwest::get(mock.uri()).await.unwrap();
    assert!(matches!(
        super::extract_with_limit(response, Protocol::Xml, 256).await,
        Err(crate::error::BzrError::ResponseTooLarge {
            limit_bytes: 256,
            ..
        })
    ));
}

#[tokio::test]
async fn attachment_stream_rejects_xml_mapper_flattening_and_overwrites() {
    let valid = xml("<base64>QQ==</base64>");
    for input in [
        valid
            .replace("<member>", "<member><member>")
            .replace("</member>", "</member></member>"),
        valid
            .replace("<member>", "<array><data><member>")
            .replace("</member>", "</member></data></array>"),
        valid.replace("<name>data</name>", "<name><string>data</string></name>"),
        valid.replace(
            "</value></member>",
            "</value><value><base64>Qg==</base64></value></member>",
        ),
        xml("<base64>QQ==</base64><string>Qg==</string>"),
        xml("<base64>QQ==</base64>Qg=="),
    ] {
        assert!(
            read(input.as_bytes(), Protocol::Xml, 1, 2048)
                .await
                .is_err(),
            "{input}"
        );
    }
}

fn decode_chunks(input: &[u8], chunk_size: usize, bulk: bool) -> (Vec<u8>, Option<String>) {
    let mut reader = super::Reader {
        response: Source::Chunks(std::collections::VecDeque::new()),
        chunk: Bytes::new(),
        position: 0,
        body: Vec::new(),
        limit: 1024,
        output: std::io::BufWriter::new(tempfile::tempfile().unwrap()),
        spans: Vec::new(),
        written: 0,
    };
    let mut decoder = super::Decoder::default();
    for mut chunk in input.chunks(chunk_size) {
        while !chunk.is_empty() {
            let consumed = if bulk {
                decoder.push_quartets(chunk, &mut reader).unwrap()
            } else {
                0
            };
            if consumed == 0 {
                decoder.push(chunk[0], &mut reader).unwrap();
                chunk = &chunk[1..];
            } else {
                chunk = &chunk[consumed..];
            }
        }
    }
    reader.finish_payload(decoder, 0).unwrap();
    let mut file = reader.output.into_inner().unwrap();
    std::io::Seek::rewind(&mut file).unwrap();
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes).unwrap();
    assert_eq!(reader.written, bytes.len() as u64);
    assert_eq!(reader.spans[0].length, reader.written);
    (bytes, reader.spans.remove(0).error)
}

#[test]
fn attachment_stream_bulk_matches_byte_decoder_across_chunk_boundaries() {
    use base64::Engine;

    for bytes in [Vec::new(), (0..=255).collect(), vec![0xfb; 6200]] {
        let encoded = base64::engine::general_purpose::STANDARD.encode(&bytes);
        let reference = decode_chunks(encoded.as_bytes(), 1, false);
        assert_eq!(reference, (bytes, None));
        for chunk in [1, 2, 3, 4, 5, 7, 8, 11, 31, 8191, 8192, 8193, 16384] {
            assert_eq!(
                decode_chunks(encoded.as_bytes(), chunk, true),
                reference,
                "chunk {chunk}, encoded length {}",
                encoded.len()
            );
        }
    }
}

#[test]
fn attachment_stream_bulk_matches_byte_decoder_at_padding() {
    for encoded in [
        "QUJDQQ==",
        "QUJDQUI=",
        "QUJDQQ==REVG",
        "QUJDQUI=REVG",
        "QQ==QUJDREVG",
        "QUJDQR==",
        "QUJDQQ=",
        "QUJDQQ==!AAA",
    ] {
        let reference = decode_chunks(encoded.as_bytes(), 1, false);
        for chunk in 1..=encoded.len() {
            assert_eq!(
                decode_chunks(encoded.as_bytes(), chunk, true),
                reference,
                "chunk {chunk}, input {encoded}"
            );
        }
    }
}

#[test]
fn attachment_stream_bulk_matches_byte_decoder_at_first_invalid_symbol() {
    for invalid in [b'!', b' ', b'\n', 0xff] {
        for offset in 0..4 {
            let mut encoded = b"QUJDREVG".to_vec();
            encoded.extend_from_slice(&b"QUJD"[..offset]);
            encoded.push(invalid);
            encoded.extend_from_slice(b"AAAQUJDREVG");
            let reference = decode_chunks(&encoded, 1, false);
            assert!(reference.1.is_some());
            for chunk in 1..=encoded.len() {
                assert_eq!(
                    decode_chunks(&encoded, chunk, true),
                    reference,
                    "chunk {chunk}, invalid {invalid}, offset {offset}"
                );
            }
        }
    }
}

#[tokio::test]
async fn attachment_stream_bulk_json_matches_byte_sized_chunks() {
    for encoded in ["QUJDREVGQQ==", "QUJDQQ==REVG", "QUJD!AAAQUJD", "QUJDQ"] {
        let input = format!(r#"{{"data":"{encoded}"}}"#);
        let reference = read(input.as_bytes(), Protocol::Json, 1, 1024)
            .await
            .unwrap();
        let expected_error = reference.spans[0].error.clone();
        let mut expected = Vec::new();
        let mut file = reference.file;
        std::io::Seek::rewind(&mut file).unwrap();
        file.read_to_end(&mut expected).unwrap();
        for chunk in 2..=input.len() {
            let extracted = read(input.as_bytes(), Protocol::Json, chunk, 1024)
                .await
                .unwrap();
            assert_eq!(extracted.spans[0].error, expected_error, "chunk {chunk}");
            let mut bytes = Vec::new();
            let mut file = extracted.file;
            std::io::Seek::rewind(&mut file).unwrap();
            file.read_to_end(&mut bytes).unwrap();
            assert_eq!(bytes, expected, "chunk {chunk}, input {encoded}");
        }
    }
}
