//! Prompts de las operaciones de IA. Los textos viven en archivos `.md` (en
//! inglés) con huecos `{{nombre}}` que se rellenan al usarlos.

use crate::settings::UiLanguage;

const DETECT_SYSTEM: &str = include_str!("detect_system.md");
const DETECT_TASK: &str = include_str!("detect_task.md");
const PLAN_SYSTEM: &str = include_str!("plan_system.md");
const PLAN_TASK: &str = include_str!("plan_task.md");
const EXPLORE_SYSTEM: &str = include_str!("explore_system.md");
const EXPLORE_TASK: &str = include_str!("explore_task.md");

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

/// Prompt de sistema del plan directo: el bloque de perfil y el idioma.
pub(crate) fn plan_system(profile: &str, lang: UiLanguage) -> String {
    render(
        PLAN_SYSTEM,
        &[("profile", profile), ("language", language_name(lang))],
    )
}

/// Prompt de tarea del plan directo de `technology`; con `repo_notes`, el
/// plan debe seguir el uso que describen.
pub(crate) fn plan_task(technology: &str, repo_notes: Option<&str>) -> String {
    let notes = repo_notes
        .map(|notes| {
            format!(
                "\nThe learner works on a repository that uses it. Make the plan follow how \
                 THIS repository uses the technology, as these notes describe:\n\n\
                 <repository-notes>\n{notes}\n</repository-notes>\n"
            )
        })
        .unwrap_or_default();
    render(
        PLAN_TASK,
        &[("technology", technology), ("repo_notes", &notes)],
    )
}

/// Prompt de sistema de la exploración enfocada en una tecnología.
pub(crate) fn explore_system(profile: &str, lang: UiLanguage) -> String {
    render(
        EXPLORE_SYSTEM,
        &[("profile", profile), ("language", language_name(lang))],
    )
}

/// Prompt de tarea de la exploración enfocada en `technology` del repo.
pub(crate) fn explore_task(technology: &str, repo_name: &str) -> String {
    render(
        EXPLORE_TASK,
        &[("technology", technology), ("repo_name", repo_name)],
    )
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

    #[test]
    fn plan_prompts_have_no_placeholders_left() {
        let system = plan_system("PERFIL", UiLanguage::En);
        assert!(system.contains("PERFIL") && system.contains("English"));
        assert!(!system.contains("{{"), "{system}");
        let task = plan_task("Docker", None);
        assert!(task.contains("\"Docker\""), "{task}");
        assert!(
            !task.contains("{{") && !task.contains("repository-notes"),
            "{task}"
        );
        let task = plan_task("Docker", Some("NOTAS {{x}}"));
        assert!(
            task.contains("NOTAS {{x}}") && task.contains("THIS repository"),
            "{task}"
        );
    }

    #[test]
    fn explore_prompts_have_no_placeholders_left() {
        let system = explore_system("PERFIL", UiLanguage::Es);
        assert!(system.contains("PERFIL") && system.contains("Spanish"));
        assert!(!system.contains("{{"), "{system}");
        let task = explore_task("Tauri", "mi-repo");
        assert!(task.contains("\"Tauri\"") && task.contains("\"mi-repo\""));
        assert!(task.contains("finish") && task.contains("1,500"));
        assert!(!task.contains("{{"), "{task}");
    }
}
