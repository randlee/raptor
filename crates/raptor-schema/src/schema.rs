use crate::error::{Error, ErrorCategory, TableId};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

macro_rules! scalar {
    ($name:ident) => {
        #[derive(
            Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
        )]
        #[serde(try_from = "String")]
        pub struct $name(String);
        impl $name {
            pub fn as_str(&self) -> &str {
                &self.0
            }
        }
        impl AsRef<str> for $name {
            fn as_ref(&self) -> &str {
                self.as_str()
            }
        }
        impl std::fmt::Display for $name {
            fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                formatter.write_str(self.as_str())
            }
        }
        impl TryFrom<String> for $name {
            type Error = Error;
            fn try_from(text: String) -> Result<Self, Error> {
                validate_typed_scalar(ScalarKind::$name, &text, IdDigits::default())?;
                Ok(Self(text))
            }
        }
    };
}
/// Digit count of the numeric part of a record id, set per repository by
/// `record_id_digits` in `.raptor/raptor.toml`. The default is four (`ADR-0061`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(try_from = "RawIdDigits")]
pub enum IdDigits {
    Three,
    #[default]
    Four,
}
impl IdDigits {
    /// The digit count as a number.
    pub const fn get(self) -> u8 {
        match self {
            Self::Three => 3,
            Self::Four => 4,
        }
    }
    fn id_cause(self) -> &'static str {
        match self {
            Self::Three => "an ID with REQ, NFR, or ADR prefix and three digits",
            Self::Four => "an ID with REQ, NFR, or ADR prefix and four digits",
        }
    }
}
impl TryFrom<u8> for IdDigits {
    type Error = Error;
    fn try_from(count: u8) -> Result<Self, Error> {
        RawIdDigits::Number(count.into()).try_into()
    }
}
/// A configured digit count as found, before it is checked against 3 or 4.
#[derive(Deserialize)]
#[serde(untagged)]
pub(crate) enum RawIdDigits {
    Number(i64),
    Text(String),
    Other(serde::de::IgnoredAny),
}
impl TryFrom<RawIdDigits> for IdDigits {
    type Error = Error;
    fn try_from(raw: RawIdDigits) -> Result<Self, Error> {
        let found = match raw {
            RawIdDigits::Number(3) => return Ok(Self::Three),
            RawIdDigits::Number(4) => return Ok(Self::Four),
            RawIdDigits::Number(other) => other.to_string(),
            RawIdDigits::Text(text) => text,
            RawIdDigits::Other(_) => "a value that is not an integer".to_owned(),
        };
        Err(Error::scalar(
            ErrorCategory::UnknownVariant,
            &found,
            "record_id_digits of 3 or 4",
        ))
    }
}

/// A validated identifier and its cached record kind.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "ShapedId", into = "String")]
pub struct Id {
    text: String,
    kind: RecordKind,
}
impl JsonSchema for Id {
    fn schema_name() -> String {
        "Id".to_owned()
    }
    fn json_schema(generator: &mut schemars::r#gen::SchemaGenerator) -> schemars::schema::Schema {
        <String as JsonSchema>::json_schema(generator)
    }
}
impl Id {
    pub fn as_str(&self) -> &str {
        &self.text
    }
    pub fn kind(&self) -> RecordKind {
        self.kind
    }
}
impl AsRef<str> for Id {
    fn as_ref(&self) -> &str {
        self.as_str()
    }
}
impl std::fmt::Display for Id {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.as_str())
    }
}
impl Id {
    /// Parse `text` as an id with exactly `digits` digits.
    pub fn parse(text: String, digits: IdDigits) -> Result<Self, Error> {
        match parse_id(&text, Some(digits)) {
            Some(kind) => Ok(Self { text, kind }),
            None => Err(Error::scalar(
                ErrorCategory::InvalidId,
                &text,
                digits.id_cause(),
            )),
        }
    }
}
/// Uses the default four digits; see [`Id::parse`] for a repository's width.
impl TryFrom<String> for Id {
    type Error = Error;
    fn try_from(text: String) -> Result<Self, Error> {
        Self::parse(text, IdDigits::default())
    }
}
/// An id of either supported width. Serde decodes to this shape; `accept`
/// then enforces the repository's digit count on every id in the record.
#[derive(Deserialize)]
struct ShapedId(String);
impl TryFrom<ShapedId> for Id {
    type Error = Error;
    fn try_from(shaped: ShapedId) -> Result<Self, Error> {
        let text = shaped.0;
        match parse_id(&text, None) {
            Some(kind) => Ok(Self { text, kind }),
            None => Err(Error::scalar(
                ErrorCategory::InvalidId,
                &text,
                IdDigits::default().id_cause(),
            )),
        }
    }
}
impl From<Id> for String {
    fn from(id: Id) -> Self {
        id.text
    }
}
/// `digits` of `None` accepts either supported width.
fn parse_id(text: &str, digits: Option<IdDigits>) -> Option<RecordKind> {
    let mut parts = text.split('-');
    let (Some(_), Some(project), Some(number), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return None;
    };
    let kind = RecordKind::from_id(text)?;
    ((2..=5).contains(&project.len())
        && project.bytes().all(|byte| byte.is_ascii_uppercase())
        && digits.map_or((3..=4).contains(&number.len()), |width| {
            number.len() == usize::from(width.get())
        })
        && number.bytes().all(|byte| byte.is_ascii_digit()))
    .then_some(kind)
}
scalar!(Version);
scalar!(Date);
#[derive(Clone, Copy)]
pub(crate) enum ScalarKind {
    Id,
    Version,
    Date,
}
impl ScalarKind {
    pub(crate) fn parse(name: &str) -> Option<Self> {
        match name {
            "Id" => Some(Self::Id),
            "Version" => Some(Self::Version),
            "Date" => Some(Self::Date),
            _ => None,
        }
    }
}
pub fn validate_scalar(kind: &str, text: &str) -> Result<(), Error> {
    validate_scalar_with_digits(kind, text, IdDigits::default())
}
/// Like [`validate_scalar`], with a repository's id digit count.
pub fn validate_scalar_with_digits(kind: &str, text: &str, digits: IdDigits) -> Result<(), Error> {
    match ScalarKind::parse(kind) {
        Some(kind) => validate_typed_scalar(kind, text, digits),
        None => Err(Error::scalar(
            ErrorCategory::UnknownVariant,
            kind,
            "one of Id, Version, or Date",
        )),
    }
}
pub(crate) fn validate_typed_scalar(
    kind: ScalarKind,
    text: &str,
    width: IdDigits,
) -> Result<(), Error> {
    let digits = |part: &str| part.bytes().all(|byte| byte.is_ascii_digit());
    let parts: Vec<_> = text.split('-').collect();
    let valid = match (kind, parts.as_slice()) {
        (ScalarKind::Id, _) => parse_id(text, Some(width)).is_some(),
        (ScalarKind::Version, _) => {
            let components: Vec<_> = text.split('.').collect();
            components.len() == 3
                && components.iter().all(|part| {
                    !part.is_empty() && digits(part) && (part.len() == 1 || !part.starts_with('0'))
                })
        }
        (ScalarKind::Date, [year, month, day]) => {
            let leap = year.parse::<u16>().is_ok_and(|year| {
                year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400))
            });
            let end = match *month {
                "02" if leap => 29,
                "02" => 28,
                "04" | "06" | "09" | "11" => 30,
                "01" | "03" | "05" | "07" | "08" | "10" | "12" => 31,
                _ => 0,
            };
            year.len() == 4
                && digits(year)
                && day.len() == 2
                && digits(day)
                && day.parse::<u8>().is_ok_and(|day| (1..=end).contains(&day))
        }
        _ => false,
    };
    if valid {
        return Ok(());
    }
    let (category, cause) = match kind {
        ScalarKind::Id => (ErrorCategory::InvalidId, width.id_cause()),
        ScalarKind::Version => (ErrorCategory::InvalidVersion, "a version in N.N.N format"),
        ScalarKind::Date => (ErrorCategory::InvalidDate, "a valid YYYY-MM-DD date"),
    };
    Err(Error::scalar(category, text, cause))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum Status {
    Draft,
    Proposed,
    Active,
    Approved,
    Deprecated,
    Superseded,
}

#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
pub enum RecordKind {
    Req,
    Nfr,
    Adr,
}

impl RecordKind {
    pub const ALL: [Self; 3] = [Self::Req, Self::Nfr, Self::Adr];
    pub const fn prefix(self) -> &'static str {
        match self {
            Self::Req => "REQ-",
            Self::Nfr => "NFR-",
            Self::Adr => "ADR-",
        }
    }
    pub fn from_id(value: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|kind| value.starts_with(kind.prefix()))
    }
}

pub(crate) fn record_kinds(table: crate::error::TableId) -> &'static [RecordKind] {
    match table {
        crate::error::TableId::Req => &[RecordKind::Req, RecordKind::Nfr],
        crate::error::TableId::Dec => &[RecordKind::Adr],
    }
}

/// Enforce the same table/kind authority used by SQL and schema emission.
pub(crate) fn validate_table_id(table: TableId, id: &Id) -> Result<(), Error> {
    let kinds = record_kinds(table);
    if kinds.contains(&id.kind()) {
        return Ok(());
    }
    let prefixes = kinds
        .iter()
        .map(|kind| kind.prefix())
        .collect::<Vec<_>>()
        .join(", ");
    Err(Error::scalar(
        ErrorCategory::InvalidId,
        id.as_str(),
        &format!("an identifier for {} with prefix: {prefixes}", table.name()),
    )
    .at("/id", None))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum Modal {
    Must,
    Should,
    MustNot,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
pub struct Identity {
    pub id: Id,
    pub title: String,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
pub struct Lifecycle {
    pub status: Status,
    pub version: Version,
    pub created: Date,
    pub last_updated: Date,
    pub owner: String,
    pub supersedes: Option<Id>,
    pub superseded_by: Option<Id>,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Statement {
    pub modal: Modal,
    pub text: String,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CheckItem {
    pub text: String,
    pub checked: Option<bool>,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct IdItem {
    pub id: Id,
    pub note: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LinkItem {
    pub text: String,
    pub href: String,
    pub note: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RelatedDocuments {
    pub text: String,
    pub requirements: Vec<IdItem>,
    pub architecture_decisions: Vec<IdItem>,
    pub design_documents: Vec<LinkItem>,
    pub work_items: Vec<LinkItem>,
    pub external_references: Vec<LinkItem>,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RequirementStatement {
    pub text: String,
    pub statements: Vec<Statement>,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SuccessCriteria {
    pub text: String,
    pub acceptance_criteria: Vec<CheckItem>,
    pub test_evidence: Vec<String>,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Dependencies {
    pub text: String,
    pub requires: Vec<IdItem>,
    pub related: Vec<IdItem>,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProductApplicability {
    pub text: String,
    pub applies_to: Vec<String>,
    pub does_not_apply_to: Vec<String>,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ImplementationNotes {
    pub text: String,
    pub key_considerations: Vec<String>,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TestStrategy {
    pub text: String,
    pub test_types: Vec<String>,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Alternative {
    pub name: String,
    pub description: String,
    pub pros: Vec<String>,
    pub cons: Vec<String>,
    pub why_rejected: String,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Alternatives {
    pub text: String,
    pub groups: Vec<Alternative>,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Context {
    pub text: String,
    pub background: String,
    pub problem_statement: String,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DecisionSection {
    pub text: String,
    pub chosen_approach: String,
    pub key_principles: Vec<String>,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DecisionRationale {
    pub text: String,
    pub benefits: Vec<String>,
    pub trade_offs: Vec<String>,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Consequences {
    pub text: String,
    pub positive: Vec<String>,
    pub negative: Vec<String>,
    pub neutral: Vec<String>,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Implementation {
    pub text: String,
    pub key_components: Vec<String>,
    pub integration_points: Vec<String>,
    pub code_examples: String,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ImpactAnalysis {
    pub text: String,
    pub affected_components: String,
    pub performance_impact: String,
    pub security_impact: String,
    pub maintainability_impact: String,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
pub struct Requirement {
    #[serde(flatten)]
    pub identity: Identity,
    #[serde(flatten)]
    pub lifecycle: Lifecycle,
    pub requirement_statement: RequirementStatement,
    pub rationale: String,
    pub success_criteria: SuccessCriteria,
    pub dependencies: Dependencies,
    pub product_applicability: ProductApplicability,
    pub implementation_notes: ImplementationNotes,
    pub test_strategy: TestStrategy,
    pub related_documents: RelatedDocuments,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
pub struct Decision {
    #[serde(flatten)]
    pub identity: Identity,
    #[serde(flatten)]
    pub lifecycle: Lifecycle,
    pub decision_date: Date,
    pub context: Context,
    pub decision: DecisionSection,
    pub rationale: DecisionRationale,
    pub consequences: Consequences,
    pub alternatives: Alternatives,
    pub implementation: Implementation,
    pub impact_analysis: ImpactAnalysis,
    pub related_documents: RelatedDocuments,
}
