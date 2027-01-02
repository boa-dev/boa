use boa_engine::JsString;

pub(crate) mod utf8 {
    use boa_engine::JsString;
    use boa_engine::string::CodePoint;

    pub(crate) fn encode(input: &JsString) -> Vec<u8> {
        input
            .code_points()
            .flat_map(|s| match s {
                CodePoint::Unicode(c) => c.to_string().as_bytes().to_vec(),
                CodePoint::UnpairedSurrogate(_) => "\u{FFFD}".as_bytes().to_vec(),
            })
            .collect()
    }

    pub(crate) fn decode(mut input: &[u8], strip_bom: bool) -> JsString {
        if strip_bom {
            input = input.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(input);
        }
        let string = String::from_utf8_lossy(input);
        JsString::from(string.as_ref())
    }
}

/// Decodes a UTF-16 byte slice without requiring 2-byte pointer alignment.
fn decode_utf16(
    mut input: &[u8],
    bom: [u8; 2],
    strip_bom: bool,
    from_bytes: fn([u8; 2]) -> u16,
) -> JsString {
    if strip_bom {
        input = input.strip_prefix(&bom).unwrap_or(input);
    }

    let (chunks, remainder) = input.as_chunks::<2>();
    let has_dangling = !remainder.is_empty();
    let mut code_units = Vec::with_capacity(chunks.len() + usize::from(has_dangling));
    code_units.extend(chunks.iter().copied().map(from_bytes));
    if has_dangling {
        code_units.push(0xFFFD);
    }

    JsString::from(code_units.as_slice())
}

pub(crate) mod utf16le {
    use boa_engine::JsString;

    pub(crate) fn decode(input: &[u8], strip_bom: bool) -> JsString {
        super::decode_utf16(input, [0xFF, 0xFE], strip_bom, u16::from_le_bytes)
    }
}

pub(crate) mod utf16be {
    use boa_engine::JsString;

    pub(crate) fn decode(input: &[u8], strip_bom: bool) -> JsString {
        super::decode_utf16(input, [0xFE, 0xFF], strip_bom, u16::from_be_bytes)
    }
}
