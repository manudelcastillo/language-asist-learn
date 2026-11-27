//! Prompts de las operaciones de IA. Los textos viven en archivos `.md` (en
//! inglés) con huecos `{{nombre}}` que se rellenan al usarlos.

use crate::settings::UiLanguage;

const DETECT_SYSTEM: &str = include_str!("detect_system.md");
const DETECT_TASK: &str = include_str!("detect_task.md");

/// Nombre en inglés del idioma en que debe responder el modelo.
pub(crate) fn language_name(lang: UiLanguage) -> &'static str {
    match lang {
        UiLanguage::Es => "Spanish",
        UiLanguage::En => "English",
    }
}

/// Prompt de sistema de la detección: el bloque de perfil y el idioma.
pub(crate) fn detect_system(profile: &str, lang: UiLanguage) -> String {
    render(
        DETECT_SYSTEM,
        &[("profile", profile), ("language", language_name(lang))],
    )
}

/// Prompt de tarea de la detección para el repo `repo_name`.
pub(crate) fn detect_task(repo_name: &str) -> String {
    render(DETECT_TASK, &[("repo_name", repo_name)])
}

/// Sustituye cada `{{nombre}}` de `template` por su valor, en una sola
/// pasada: lo que traen los valores (el perfil lo escribe el usuario) nunca
/// se vuelve a interpretar. Un hueco sin valor se deja tal cual.
fn render(template: &str, values: &[(&str, &str)]) -> String {
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(start) = rest.find("{{") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        let value = after.find("}}").and_then(|end| {
            let name = &after[..end];
            values
                .iter()
                .find(|(key, _)| *key == name)
                .map(|(_, value)| (*value, end))
        });
        match value {
            Some((value, end)) => {
                out.push_str(value);
                rest = &after[end + 2..];
            }
            None => {
                out.push_str("{{");
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn render_fills_known_placeholders_once() {
        assert_eq!(
            render("a {{x}} b {{y}} {{z}}", &[("x", "{{y}}"), ("y", "2")]),
            "a {{y}} b 2 {{z}}"
        );
        assert_eq!(render("{{x", &[("x", "1")]), "{{x");
    }

    #[test]
    fn detect_prompts_have_no_placeholders_left() {
        let system = detect_system("PERFIL", UiLanguage::Es);
        assert!(system.contains("PERFIL") && system.contains("Spanish"));
        assert!(!system.contains("{{"), "{system}");
        let task = detect_task("mi-repo");
        assert!(task.contains("\"mi-repo\"") && task.contains("finish"));
        assert!(!task.contains("{{"), "{task}");
    }
}
