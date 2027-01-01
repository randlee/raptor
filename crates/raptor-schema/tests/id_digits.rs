//! The repository's `record_id_digits` setting: four by default, three on request.
use raptor_schema::{
    ErrorCategory, Id, IdDigits, accept, accept_with_digits, validate_scalar,
    validate_scalar_with_digits,
};
use serde_json::{Value, json};

const FIXTURE: &str = include_str!("../../../tests/fixtures/records.json");

/// The fixture with every `XXX-PRODUCT-NNNN` id rewritten to `digits` digits.
fn fixture_with_digits(digits: usize) -> Value {
    fn rewrite(value: &mut Value, digits: usize) {
        match value {
            Value::String(text) => {
                if let Some((head, number)) = text.rsplit_once('-')
                    && number.len() == 4
                    && number.bytes().all(|byte| byte.is_ascii_digit())
                    && matches!(head.split('-').next(), Some("REQ" | "NFR" | "ADR"))
                {
                    *text = format!("{head}-{}", &number[4 - digits..]);
                }
            }
            Value::Array(items) => items.iter_mut().for_each(|item| rewrite(item, digits)),
            Value::Object(fields) => fields.values_mut().for_each(|item| rewrite(item, digits)),
            _ => {}
        }
    }
    let mut fixture: Value = serde_json::from_str(FIXTURE).unwrap();
    rewrite(&mut fixture, digits);
    fixture
}

fn categories(input: &Value, digits: IdDigits) -> Vec<ErrorCategory> {
    accept_with_digits(&input.to_string(), digits)
        .errors
        .iter()
        .map(|error| error.category)
        .collect()
}

#[test]
fn default_is_four_digits_and_rejects_three() {
    assert_eq!(IdDigits::default(), IdDigits::Four);
    assert!(validate_scalar("Id", "ADR-FIX-0061").is_ok());
    let error = validate_scalar("Id", "ADR-FIX-061").unwrap_err();
    assert_eq!(error.category, ErrorCategory::InvalidId);
    assert_eq!(
        error.cause.as_ref(),
        "an ID with REQ, NFR, or ADR prefix and four digits"
    );
    assert!(Id::try_from("ADR-FIX-061".to_owned()).is_err());
    assert!(
        accept(&fixture_with_digits(4).to_string())
            .errors
            .is_empty()
    );
    let default = accept(&fixture_with_digits(3).to_string());
    assert!(!default.errors.is_empty());
    assert!(
        default
            .errors
            .iter()
            .all(|error| error.category == ErrorCategory::InvalidId)
    );
    assert_eq!(
        serde_json::to_value(&default).unwrap(),
        serde_json::to_value(accept_with_digits(
            &fixture_with_digits(3).to_string(),
            IdDigits::Four
        ))
        .unwrap()
    );
}

#[test]
fn three_digit_repository_accepts_three_and_rejects_four() {
    let three = IdDigits::Three;
    assert!(validate_scalar_with_digits("Id", "ADR-FIX-061", three).is_ok());
    let error = validate_scalar_with_digits("Id", "ADR-FIX-0061", three).unwrap_err();
    assert_eq!(error.category, ErrorCategory::InvalidId);
    assert_eq!(
        error.cause.as_ref(),
        "an ID with REQ, NFR, or ADR prefix and three digits"
    );
    assert!(Id::parse("REQ-FIX-012".to_owned(), three).is_ok());
    assert!(Id::parse("REQ-FIX-0012".to_owned(), three).is_err());

    let accepted = accept_with_digits(&fixture_with_digits(3).to_string(), three);
    assert!(accepted.errors.is_empty(), "{:?}", accepted.errors);
    assert_eq!(accepted.batch.requirements().count(), 2);
    assert_eq!(accepted.batch.decisions().count(), 2);
    let four = categories(&fixture_with_digits(4), three);
    assert!(!four.is_empty());
    assert!(
        four.iter()
            .all(|category| *category == ErrorCategory::InvalidId)
    );
}

#[test]
fn a_mixed_width_reference_is_rejected_at_the_repository_width() {
    let mut input = fixture_with_digits(3);
    input["requirements"][0]["dependencies"]["requires"][0]["id"] = json!("NFR-FIX-0001");
    let accepted = accept_with_digits(&input.to_string(), IdDigits::Three);
    let invalid: Vec<_> = accepted
        .errors
        .iter()
        .filter(|error| error.category == ErrorCategory::InvalidId)
        .collect();
    assert_eq!(invalid.len(), 1);
    assert_eq!(
        invalid[0].field_path.as_ref(),
        "/dependencies/requires/0/id"
    );
}

#[test]
fn only_three_and_four_are_valid_settings() {
    assert_eq!(IdDigits::try_from(3).unwrap(), IdDigits::Three);
    assert_eq!(IdDigits::try_from(4).unwrap(), IdDigits::Four);
    for bad in [0_u8, 1, 2, 5, 8] {
        let error = IdDigits::try_from(bad).unwrap_err();
        assert_eq!(error.category, ErrorCategory::UnknownVariant);
        assert!(error.cause.contains("record_id_digits of 3 or 4"));
        assert_eq!(error.offending_value.as_ref(), &json!(bad.to_string()));
    }
}
