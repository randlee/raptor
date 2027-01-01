mod accept;
mod batch;
mod boundary;
mod emit;
mod error;
mod fields;
mod inventory;
mod metadata;
mod normative;
mod protocol;
mod provenance;
mod rule;
mod schema;
mod schema_contract;
pub use accept::{Accepted, accept, accept_with_digits};
pub use batch::{Batch, RowRef};
pub use boundary::pointer_contract;
pub use emit::{FieldMeta, MetaLevel, MetaShape, Role, field_table, json_schema, sql_ddl};
pub use error::{Error, ErrorCategory, ItemIndex, RecordPosition, TableId};
pub use inventory::Summary;
pub use metadata::FieldScope;
pub use normative::{ModalMismatch, modal_mismatch};
pub use provenance::{MATCH_COLUMNS, POINTER_COLUMNS, POINTER_EXPECT, POINTER_KIND};
pub use rule::Rule;
pub use schema::{
    Alternative, Alternatives, CheckItem, Consequences, Context, Date, Decision, DecisionRationale,
    DecisionSection, Dependencies, Id, IdDigits, IdItem, Identity, ImpactAnalysis, Implementation,
    ImplementationNotes, Lifecycle, LinkItem, Modal, ProductApplicability, RecordKind,
    RelatedDocuments, Requirement, RequirementStatement, Statement, Status, SuccessCriteria,
    TestStrategy, Version, validate_scalar, validate_scalar_with_digits,
};

#[cfg(feature = "python")]
mod python {
    use super::{Error, ErrorCategory, IdDigits, emit, schema};
    use crate::schema::RawIdDigits;
    use pyo3::{exceptions::PyValueError, prelude::*, types::PyDict};
    pyo3::create_exception!(raptor_schema, SchemaError, PyValueError);

    fn json(py: Python<'_>, value: impl serde::Serialize) -> PyResult<String> {
        match serde_json::to_string(&value) {
            Ok(output) => Ok(output),
            Err(error) => fail(py, Error::serialization("a serializable result", error)),
        }
    }
    fn fail<T>(py: Python<'_>, error: Error) -> PyResult<T> {
        let exception = SchemaError::new_err(error.to_string());
        let fields = py
            .import("json")?
            .call_method1(
                "loads",
                (serde_json::to_string(&error)
                    .map_err(|failure| PyValueError::new_err(failure.to_string()))?,),
            )?
            .downcast_into::<PyDict>()?;
        for (name, value) in fields.iter() {
            exception
                .value(py)
                .setattr(name.extract::<String>()?, value)?;
        }
        Err(exception)
    }
    #[pyfunction]
    fn sql_ddl() -> String {
        emit::sql_ddl()
    }
    #[pyfunction]
    fn pointer_contract(py: Python<'_>) -> PyResult<String> {
        json(py, crate::pointer_contract())
    }
    #[pyfunction]
    fn json_schema(py: Python<'_>) -> PyResult<String> {
        json(py, emit::json_schema())
    }
    #[pyfunction]
    fn field_table(py: Python<'_>, table: &str) -> PyResult<String> {
        match super::TableId::ALL.iter().find(|kind| kind.name() == table) {
            Some(kind) => json(py, emit::field_table(*kind)),
            None => fail(
                py,
                Error::scalar(
                    ErrorCategory::UnknownVariant,
                    table,
                    "one of requirements or decisions",
                ),
            ),
        }
    }
    #[pyfunction]
    #[pyo3(signature = (kind, text, id_digits=4))]
    fn validate_scalar(py: Python<'_>, kind: &str, text: &str, id_digits: u8) -> PyResult<()> {
        let digits = match IdDigits::try_from(id_digits) {
            Ok(digits) => digits,
            Err(error) => return fail(py, error),
        };
        match schema::validate_scalar_with_digits(kind, text, digits) {
            Ok(()) => Ok(()),
            Err(error) => fail(py, error),
        }
    }
    /// Check a configured `record_id_digits` value and return it as a number.
    #[pyfunction]
    fn record_id_digits(py: Python<'_>, value: &Bound<'_, PyAny>) -> PyResult<u8> {
        let raw = if let Ok(number) = value.extract::<i64>() {
            RawIdDigits::Number(number)
        } else if let Ok(text) = value.extract::<String>() {
            RawIdDigits::Text(text)
        } else {
            RawIdDigits::Other(serde::de::IgnoredAny)
        };
        match IdDigits::try_from(raw) {
            Ok(digits) => Ok(digits.get()),
            Err(error) => fail(py, error),
        }
    }
    #[pyfunction]
    fn modal_mismatch(py: Python<'_>, modal: &str, text: &str) -> PyResult<Option<String>> {
        let label = match serde_json::from_value(serde_json::json!(modal)) {
            Ok(label) => label,
            Err(_) => {
                return fail(
                    py,
                    Error::scalar(
                        ErrorCategory::UnknownVariant,
                        modal,
                        "one of Must, Should, or MustNot",
                    ),
                );
            }
        };
        crate::modal_mismatch(label, text)
            .map(|mismatch| json(py, mismatch))
            .transpose()
    }
    #[pyfunction]
    #[pyo3(signature = (input, id_digits=4))]
    fn accept(py: Python<'_>, input: &str, id_digits: u8) -> PyResult<String> {
        match IdDigits::try_from(id_digits) {
            Ok(digits) => json(py, crate::accept_with_digits(input, digits)),
            Err(error) => fail(py, error),
        }
    }
    #[pymodule]
    fn raptor_schema(module: &Bound<'_, PyModule>) -> PyResult<()> {
        module.add("SchemaError", module.py().get_type::<SchemaError>())?;
        module.add_function(wrap_pyfunction!(sql_ddl, module)?)?;
        module.add_function(wrap_pyfunction!(json_schema, module)?)?;
        module.add_function(wrap_pyfunction!(pointer_contract, module)?)?;
        module.add_function(wrap_pyfunction!(field_table, module)?)?;
        module.add_function(wrap_pyfunction!(validate_scalar, module)?)?;
        module.add_function(wrap_pyfunction!(record_id_digits, module)?)?;
        module.add_function(wrap_pyfunction!(modal_mismatch, module)?)?;
        module.add_function(wrap_pyfunction!(accept, module)?)
    }
}
