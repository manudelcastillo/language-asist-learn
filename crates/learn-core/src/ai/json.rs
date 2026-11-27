//! Extracción tolerante de JSON de las respuestas de los modelos.

use serde::de::DeserializeOwned;

use super::{AiError, AiProvider, ChatMessage, ChatRequest, Role, Usage};

/// Parsea JSON aunque venga entre vallas de código o rodeado de prosa.
pub fn parse_json_lenient<T: DeserializeOwned>(text: &str) -> Result<T, AiError> {
    parse_lenient(text).map_err(AiError::InvalidResponse)
}

/// Fallo de [`complete_json`], con los tokens que se gastaron antes de
/// fallar (cero si la primera llamada ya falló): quien lo recibe los registra.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JsonFailure {
    pub error: AiError,
    pub usage: Usage,
}

impl From<AiError> for JsonFailure {
    fn from(error: AiError) -> Self {
        Self {
            error,
            usage: Usage::default(),
        }
    }
}

impl From<JsonFailure> for AiError {
    fn from(failure: JsonFailure) -> Self {
        failure.error
    }
}

impl From<JsonFailure> for crate::Error {
    fn from(failure: JsonFailure) -> Self {
        failure.error.into()
    }
}

/// Pide una respuesta JSON y, si no se puede parsear, reintenta una sola vez
/// pidiendo al modelo que la corrija. Una respuesta cortada por longitud no
/// se reintenta (volvería a cortarse): falla con [`AiError::Truncated`]. El
/// `Usage` suma los intentos, también en el fallo ([`JsonFailure::usage`]).
pub async fn complete_json<T: DeserializeOwned>(
    p: &dyn AiProvider,
    req: ChatRequest,
) -> Result<(T, Usage), JsonFailure> {
    let first = p.complete(req.clone()).await?;
    if first.truncated {
        return Err(JsonFailure {
            error: AiError::Truncated,
            usage: first.usage,
        });
    }
    let error = match parse_lenient(&first.text) {
        Ok(value) => return Ok((value, first.usage)),
        Err(error) => error,
    };

    let mut retry = req;
    retry.messages.push(ChatMessage {
        role: Role::Assistant,
        content: first.text,
    });
    retry.messages.push(ChatMessage {
        role: Role::User,
        content: format!("Tu respuesta no era JSON válido: {error}. Responde solo con el JSON."),
    });
    let spent = first.usage;
    let second = p.complete(retry).await.map_err(|error| JsonFailure {
        error,
        usage: spent,
    })?;
    let usage = spent + second.usage;
    if second.truncated {
        return Err(JsonFailure {
            error: AiError::Truncated,
            usage,
        });
    }
    match parse_lenient(&second.text) {
        Ok(value) => Ok((value, usage)),
        Err(error) => Err(JsonFailure {
            error: AiError::InvalidResponse(error),
            usage,
        }),
    }
}

fn parse_lenient<T: DeserializeOwned>(text: &str) -> Result<T, String> {
    let unfenced = strip_code_fences(text);
    let first_error = match serde_json::from_str(unfenced) {
        Ok(value) => return Ok(value),
        Err(error) => error.to_string(),
    };
    if let (Some(start), Some(end)) = (unfenced.find('{'), unfenced.rfind('}'))
        && start < end
        && let Ok(value) = serde_json::from_str(&unfenced[start..=end])
    {
        return Ok(value);
    }
    Err(first_error)
}

/// Quita una valla de código Markdown (```` ``` ```` o ```` ```json ````) que
/// envuelva todo el texto.
fn strip_code_fences(text: &str) -> &str {
    let trimmed = text.trim();
    let Some(rest) = trimmed.strip_prefix("```") else {
        return trimmed;
    };
    // Descarta la etiqueta de lenguaje del resto de la primera línea.
    let body = rest.split_once('\n').map_or("", |(_, body)| body);
    body.trim_end().strip_suffix("```").unwrap_or(body).trim()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ai::{
        ChatMessage, ChatResponse, ModelInfo, Role, StreamEvent, ToolRequest, ToolResponse,
    };
    use crate::settings::ProviderKind;
    use async_trait::async_trait;
    use futures::stream::BoxStream;
    use serde::Deserialize;
    use std::sync::Mutex;

    #[derive(Debug, Deserialize, PartialEq)]
    struct A {
        a: i32,
    }

    /// Proveedor de test que devuelve respuestas predefinidas en orden y
    /// registra las peticiones recibidas.
    struct ScriptedProvider {
        responses: Mutex<Vec<String>>,
        calls: Mutex<Vec<ChatRequest>>,
        /// Las respuestas llegan cortadas por longitud.
        truncated: bool,
    }

    impl ScriptedProvider {
        fn new(responses: &[&str]) -> Self {
            Self {
                responses: Mutex::new(responses.iter().rev().map(|s| s.to_string()).collect()),
                calls: Mutex::new(Vec::new()),
                truncated: false,
            }
        }
    }

    #[async_trait]
    impl AiProvider for ScriptedProvider {
        fn kind(&self) -> ProviderKind {
            ProviderKind::Anthropic
        }

        async fn list_models(&self) -> Result<Vec<ModelInfo>, AiError> {
            Ok(Vec::new())
        }

        async fn complete(&self, req: ChatRequest) -> Result<ChatResponse, AiError> {
            self.calls.lock().unwrap().push(req);
            let text = self
                .responses
                .lock()
                .unwrap()
                .pop()
                .expect("sin respuestas");
            Ok(ChatResponse {
                text,
                truncated: self.truncated,
                usage: Usage {
                    input_tokens: 10,
                    cached_input_tokens: 0,
                    output_tokens: 5,
                },
            })
        }

        async fn stream(
            &self,
            _req: ChatRequest,
        ) -> Result<BoxStream<'static, Result<StreamEvent, AiError>>, AiError> {
            unimplemented!("no se usa en estos tests")
        }

        async fn complete_with_tools(&self, _req: ToolRequest) -> Result<ToolResponse, AiError> {
            unimplemented!("no se usa en estos tests")
        }
    }

    fn request() -> ChatRequest {
        ChatRequest {
            model: "m".into(),
            system: None,
            messages: vec![
                ChatMessage {
                    role: Role::User,
                    content: "Te paso un texto.".into(),
                },
                ChatMessage {
                    role: Role::User,
                    content: "Dame el JSON.".into(),
                },
            ],
            max_tokens: None,
            json_schema: None,
        }
    }

    #[test]
    fn lenient_plain() {
        assert_eq!(parse_json_lenient::<A>("{\"a\":1}").unwrap(), A { a: 1 });
    }

    #[test]
    fn lenient_fenced() {
        assert_eq!(
            parse_json_lenient::<A>("```json\n{\"a\":1}\n```").unwrap(),
            A { a: 1 }
        );
        assert_eq!(
            parse_json_lenient::<A>("```\n{\"a\":1}\n```").unwrap(),
            A { a: 1 }
        );
    }

    #[test]
    fn lenient_with_prose() {
        let text = "Aquí tienes:\n{\"a\":1}\nEspero que sirva";
        assert_eq!(parse_json_lenient::<A>(text).unwrap(), A { a: 1 });
    }

    #[test]
    fn lenient_invalid_is_invalid_response() {
        let err = parse_json_lenient::<A>("no hay json aquí").unwrap_err();
        assert!(matches!(err, AiError::InvalidResponse(_)), "{err:?}");
    }

    #[tokio::test]
    async fn complete_json_retries_once() {
        let provider = ScriptedProvider::new(&["nope", "{\"a\":1}"]);
        let (value, usage) = complete_json::<A>(&provider, request()).await.unwrap();
        assert_eq!(value, A { a: 1 });
        assert_eq!(
            usage,
            Usage {
                input_tokens: 20,
                cached_input_tokens: 0,
                output_tokens: 10
            }
        );

        let calls = provider.calls.lock().unwrap();
        assert_eq!(calls.len(), 2);
        let retry = &calls[1].messages;
        assert_eq!(retry.len(), 4, "2 originales + assistant + user");
        assert_eq!(retry[..2], calls[0].messages[..]);
        assert_eq!(retry[2].role, Role::Assistant);
        assert_eq!(retry[2].content, "nope");
        assert_eq!(retry[3].role, Role::User);
        assert!(
            retry[3]
                .content
                .starts_with("Tu respuesta no era JSON válido: ")
        );
        assert!(retry[3].content.ends_with(". Responde solo con el JSON."));
    }

    #[tokio::test]
    async fn complete_json_gives_up_after_retry() {
        let provider = ScriptedProvider::new(&["nope", "tampoco"]);
        let failure = complete_json::<A>(&provider, request()).await.unwrap_err();
        assert!(
            matches!(failure.error, AiError::InvalidResponse(_)),
            "{failure:?}"
        );
        assert_eq!(
            failure.usage,
            Usage {
                input_tokens: 20,
                cached_input_tokens: 0,
                output_tokens: 10
            }
        );
        assert_eq!(provider.calls.lock().unwrap().len(), 2);
    }

    #[tokio::test]
    async fn complete_json_does_not_retry_a_cut_off_answer() {
        let mut provider = ScriptedProvider::new(&["{\"a\": ", "{\"a\":1}"]);
        provider.truncated = true;
        let failure = complete_json::<A>(&provider, request()).await.unwrap_err();
        assert_eq!(failure.error, AiError::Truncated);
        assert_eq!(
            failure.usage,
            Usage {
                input_tokens: 10,
                cached_input_tokens: 0,
                output_tokens: 5
            }
        );
        assert_eq!(provider.calls.lock().unwrap().len(), 1);
        let error = crate::Error::from(failure);
        assert_eq!(error.kind(), "ai.truncated");
        assert_eq!(
            error.to_string(),
            "la respuesta de la IA se cortó por longitud"
        );
    }

    #[tokio::test]
    async fn complete_json_stops_if_the_retry_is_cut_off() {
        let provider = ScriptedProvider::new(&["nope", "{\"a\": "]);
        // Solo la segunda llega cortada.
        struct SecondCut(ScriptedProvider);
        #[async_trait]
        impl AiProvider for SecondCut {
            fn kind(&self) -> ProviderKind {
                ProviderKind::Anthropic
            }
            async fn list_models(&self) -> Result<Vec<ModelInfo>, AiError> {
                Ok(Vec::new())
            }
            async fn complete(&self, req: ChatRequest) -> Result<ChatResponse, AiError> {
                let first = self.0.calls.lock().unwrap().is_empty();
                let mut response = self.0.complete(req).await?;
                response.truncated = !first;
                Ok(response)
            }
            async fn stream(
                &self,
                _req: ChatRequest,
            ) -> Result<BoxStream<'static, Result<StreamEvent, AiError>>, AiError> {
                unimplemented!()
            }
            async fn complete_with_tools(
                &self,
                _req: ToolRequest,
            ) -> Result<ToolResponse, AiError> {
                unimplemented!()
            }
        }
        let provider = SecondCut(provider);
        let failure = complete_json::<A>(&provider, request()).await.unwrap_err();
        assert_eq!(failure.error, AiError::Truncated);
        assert_eq!(failure.usage.input_tokens, 20);
    }
}
