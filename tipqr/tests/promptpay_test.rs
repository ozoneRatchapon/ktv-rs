use ktv_tipqr::{
    crc16, parse_recipient, payload, payload_with_amount, qr_path, svg, Recipient, RecipientError,
    QUIET_ZONE,
};

#[test]
fn crc_matches_the_ccitt_false_check_value() {
    assert_eq!(crc16(b"123456789"), 0x29B1);
}

#[test]
fn mobile_numbers_become_0066_and_nine_digits() {
    let want = Recipient::Phone("0066812345678".into());
    for typed in [
        "0812345678",
        "081-234-5678",
        " 081 234 5678 ",
        "+66812345678",
        "66812345678",
    ] {
        assert_eq!(parse_recipient(typed), Ok(want.clone()), "{typed}");
    }
}

#[test]
fn ids_and_wallets_by_length() {
    assert_eq!(
        parse_recipient("1-2345-67890-12-3"),
        Ok(Recipient::NationalId("1234567890123".into()))
    );
    assert_eq!(
        parse_recipient("123456789012345"),
        Ok(Recipient::EWallet("123456789012345".into()))
    );
}

#[test]
fn bad_numbers_are_refused() {
    assert_eq!(parse_recipient("  "), Err(RecipientError::Empty));
    assert_eq!(
        parse_recipient("08l2345678"),
        Err(RecipientError::NotDigits)
    );
    assert_eq!(parse_recipient("081234567"), Err(RecipientError::Length));
    // 10 digits that are not a mobile number
    assert_eq!(parse_recipient("1812345678"), Err(RecipientError::Length));
}

#[test]
fn payload_fields_and_checksum() {
    let text = payload(&parse_recipient("0812345678").unwrap());
    let body = "00020101021129370016A000000677010111011300668123456785802TH53037646304";
    assert_eq!(&text[..body.len()], body);
    assert_eq!(text.len(), body.len() + 4);
    assert_eq!(
        text[body.len()..],
        format!("{:04X}", crc16(body.as_bytes()))
    );
}

/// Fixed regression value; a separate QR reader (rqrr) decoded this exact text from the generated code.
#[test]
fn payload_for_a_known_number() {
    assert_eq!(
        payload(&parse_recipient("0801234567").unwrap()),
        "00020101021129370016A000000677010111011300668012345675802TH530376463046197"
    );
}

#[test]
fn national_id_payload_uses_sub_tag_02() {
    let text = payload(&parse_recipient("1234567890123").unwrap());
    let account = concat!("2937", "0016A000000677010111", "0213", "1234567890123");
    assert!(text.contains(account), "{text}");
}

#[test]
fn qr_svg_is_square_and_has_the_quiet_zone() {
    let qr = qr_path(&payload(&parse_recipient("0812345678").unwrap())).unwrap();
    // Version 3 (29 modules) or 4 (33) for a ~76 character payload at level M
    assert!(matches!(qr.size - 2 * QUIET_ZONE, 29 | 33), "{}", qr.size);
    assert!(qr.d.starts_with(&format!("M{QUIET_ZONE} {QUIET_ZONE}h1")));
    let markup = svg(&qr);
    assert!(markup.starts_with("<svg") && markup.ends_with("</svg>"));
    assert!(markup.contains(&format!(r#"viewBox="0 0 {0} {0}""#, qr.size)));
}

/// Settings parses on every keystroke: every prefix of a number, and odd input, must answer without panicking.
#[test]
fn every_keystroke_is_safe() {
    for number in [
        "0801234567",
        "+66801234567",
        "1234567890123",
        "123456789012345",
        "081-234-5678",
    ] {
        for end in 0..=number.len() {
            let _ = parse_recipient(&number[..end]);
        }
    }
    for odd in [
        "0",
        "6",
        "66",
        "+",
        "-",
        " ",
        "+6",
        "๐๘๑",
        "0๘",
        "08\u{0e48}",
    ] {
        let _ = parse_recipient(odd);
    }
    assert_eq!(parse_recipient("0"), Err(RecipientError::Length));
    assert_eq!(parse_recipient("+"), Err(RecipientError::Empty));
}

#[test]
fn a_set_amount_makes_a_one_payment_code_with_field_54() {
    let recipient = parse_recipient("0801234567").unwrap();
    let text = payload_with_amount(&recipient, Some(10037));
    assert!(text.starts_with("000201010212"), "{text}");
    assert!(text.contains("53037645406100.376304"), "{text}");
    // The checksum covers everything before it, "6304" included
    let (body, crc) = text.split_at(text.len() - 4);
    assert_eq!(format!("{:04X}", crc16(body.as_bytes())), crc);
    assert_eq!(
        payload_with_amount(&recipient, Some(2000))
            .matches("540520.00")
            .count(),
        1
    );
    // No amount (or 0) is the static code everyone can scan
    assert_eq!(payload_with_amount(&recipient, None), payload(&recipient));
    assert_eq!(
        payload_with_amount(&recipient, Some(0)),
        payload(&recipient)
    );
}
