/// A Rust enum stored as fixed text: `text` is both its SQL value and its
/// IPC (serde) form, so the two can never drift apart.
macro_rules! text_enum {
    ($name:ident { $($variant:ident => $text:literal),+ $(,)? }) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
        pub enum $name {
            $(#[serde(rename = $text)] $variant),+
        }

        impl $name {
            pub fn as_str(&self) -> &'static str {
                match self {
                    $(Self::$variant => $text),+
                }
            }
        }

        impl rusqlite::types::ToSql for $name {
            fn to_sql(&self) -> rusqlite::Result<rusqlite::types::ToSqlOutput<'_>> {
                Ok(rusqlite::types::ToSqlOutput::from(self.as_str()))
            }
        }

        impl rusqlite::types::FromSql for $name {
            fn column_result(
                value: rusqlite::types::ValueRef<'_>,
            ) -> rusqlite::types::FromSqlResult<Self> {
                let text = value.as_str()?;
                match text {
                    $($text => Ok(Self::$variant)),+,
                    _ => Err(rusqlite::types::FromSqlError::Other(
                        // Not the value: it came from the database (logging.rs).
                        format!("unrecognized {} value", stringify!($name)).into(),
                    )),
                }
            }
        }
    };
}

pub mod accessory;
pub mod accessory_kind;
pub mod action_type;
pub mod appearance;
pub mod database;
pub mod disposition_history;
pub mod document_attachment;
pub mod document_opening;
pub mod firearm;
pub mod firearm_type;
pub mod import_database;
pub mod insurance_policy;
pub mod photo;
pub mod record;
pub mod registration;
pub mod restore;
pub(crate) mod rules;
pub mod storage_location;
pub mod troubleshooting_log;

pub use document_attachment::DocumentAttachment;
pub use document_opening::DocumentOpening;
pub use firearm::{AcquisitionType, DispositionType, Firearm, FirearmInput, FirearmStatus};
pub use insurance_policy::{InsurancePolicy, InsurancePolicyInput};
pub use photo::Photo;
