//! Tipos del uso de herramientas (tool calling), comunes a todos los
//! proveedores: definición de herramientas, llamadas del modelo, resultados y
//! el historial de mensajes de un bucle de agente.

use super::Usage;

/// Herramienta que se ofrece al modelo. `input_schema` es un JSON Schema.
#[derive(Debug, Clone, PartialEq)]
pub struct ToolSpec {
    pub name: String,
    pub description: String,
    pub input_schema: serde_json::Value,
}

/// Llamada a una herramienta pedida por el modelo.
#[derive(Debug, Clone, PartialEq)]
pub struct ToolCall {
    /// Identificador que asigna el proveedor; el resultado lo cita.
    pub id: String,
    pub name: String,
    pub input: serde_json::Value,
}

/// Resultado de ejecutar una [`ToolCall`].
#[derive(Debug, Clone, PartialEq)]
pub struct ToolResult {
    /// `id` de la llamada a la que responde.
    pub call_id: String,
    pub name: String,
    pub content: String,
    pub is_error: bool,
}

/// Mensaje del historial de un bucle de agente.
#[derive(Debug, Clone, PartialEq)]
pub enum AgentMessage {
    User(String),
    Assistant {
        text: String,
        tool_calls: Vec<ToolCall>,
        /// Contenido del turno tal como lo devolvió el proveedor, para
        /// reenviarlo sin tocar (p. ej. los bloques de razonamiento).
        raw: Option<serde_json::Value>,
    },
    /// Resultados de todas las llamadas de un turno del asistente, en orden.
    ToolResults(Vec<ToolResult>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct ToolRequest {
    pub model: String,
    pub system: Option<String>,
    pub messages: Vec<AgentMessage>,
    pub tools: Vec<ToolSpec>,
    pub max_tokens: Option<u32>,
    /// Tamaño de la ventana de contexto, para los proveedores que lo admiten.
    pub context_tokens: Option<u32>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ToolResponse {
    pub text: String,
    pub tool_calls: Vec<ToolCall>,
    /// Contenido del turno tal como lo devolvió el proveedor.
    pub raw: Option<serde_json::Value>,
    pub usage: Usage,
    /// El turno se cortó por el tope de tokens de salida: el texto y las
    /// llamadas pueden estar incompletos.
    pub truncated: bool,
}

impl ToolResponse {
    /// Turno del asistente para añadir al historial.
    pub fn into_message(self) -> AgentMessage {
        AgentMessage::Assistant {
            text: self.text,
            tool_calls: self.tool_calls,
            raw: self.raw,
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::ai::Usage;

    #[test]
    fn usage_equivalent_input() {
        let usage = Usage {
            input_tokens: 1_000,
            cached_input_tokens: 5_000,
            output_tokens: 3,
        };
        assert_eq!(usage.equivalent_input(), 1_500);
    }

    #[test]
    fn usage_add_sums_cached() {
        let a = Usage {
            input_tokens: 1,
            cached_input_tokens: 10,
            output_tokens: 100,
        };
        let b = Usage {
            input_tokens: 2,
            cached_input_tokens: 20,
            output_tokens: 200,
        };
        assert_eq!(
            a + b,
            Usage {
                input_tokens: 3,
                cached_input_tokens: 30,
                output_tokens: 300,
            }
        );
    }

    #[test]
    fn into_message_keeps_raw() {
        let call = ToolCall {
            id: "toolu_1".into(),
            name: "read_file".into(),
            input: json!({"path": "a.rs"}),
        };
        let raw = json!([{"type": "thinking", "thinking": "", "signature": "s"}]);
        let response = ToolResponse {
            text: "Miro.".into(),
            tool_calls: vec![call.clone()],
            raw: Some(raw.clone()),
            usage: Usage::default(),
            truncated: false,
        };
        assert_eq!(
            response.into_message(),
            AgentMessage::Assistant {
                text: "Miro.".into(),
                tool_calls: vec![call],
                raw: Some(raw),
            }
        );
    }
}
