//! Deserialización tolerante para datos guardados por otra versión de la app.
//!
//! Un valor de enum desconocido (p. ej. un proveedor que añadió una versión
//! más nueva) no debe hacer ilegible todo el documento: el campo cae a un
//! valor razonable y el resto se conserva. La serialización no cambia.

use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer};

/// Deserializa `T`; si el valor no es válido, devuelve `fallback()`.
pub(crate) fn or_else<'de, D, T>(
    deserializer: D,
    fallback: impl FnOnce() -> T,
) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: DeserializeOwned,
{
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(serde_json::from_value(value).unwrap_or_else(|_| fallback()))
}

/// Un campo `null` (o ausente, con `#[serde(default)]`) cuenta como el valor
/// por defecto.
pub(crate) fn null_as_default<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de> + Default,
{
    Ok(Option::<T>::deserialize(deserializer)?.unwrap_or_default())
}
