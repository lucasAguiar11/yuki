//! Parse external API collections (OpenAPI, Swagger, Postman, Insomnia v4/v5,
//! Bruno, Yaak) into a shared IR, then convert that IR to `yuki-core` types.
//! Voleeo bundles are already core types and skip the IR. Pure — no storage,
//! no disk. Callers drive `preview` → `plan` → persist.

mod bruno;
pub mod convert;
pub mod detect;
mod insomnia;
mod insomnia_v5;
pub mod ir;
mod openapi;
mod postman;
mod swagger;
mod util;
mod voleeo;
mod yaak;

use std::collections::HashSet;

pub use convert::{build_plan, filter_items, preview_nodes, ConvertedPlan, ImportNode};
pub use detect::{detect_format, ImportFormat};
pub use ir::*;

#[derive(thiserror::Error, Debug)]
pub enum ImportError {
    #[error("unrecognized collection format")]
    UnknownFormat,
    #[error("parse error: {0}")]
    Parse(String),
    #[error("unsupported: {0}")]
    Unsupported(String),
}

/// Parse `content` in the given format into the IR. Voleeo bundles have no IR
/// form — use `preview`/`plan`.
pub fn parse(format: ImportFormat, content: &str) -> Result<ImportedCollection, ImportError> {
    match format {
        ImportFormat::OpenApi => openapi::parse_openapi(content),
        ImportFormat::Swagger2 => swagger::parse_swagger2(content),
        ImportFormat::Postman => postman::parse_postman(content),
        ImportFormat::Insomnia => insomnia::parse_insomnia(content),
        ImportFormat::Bruno => bruno::parse_bruno(content),
        ImportFormat::Yaak => yaak::parse_yaak(content),
        ImportFormat::Voleeo => Err(ImportError::Unsupported(
            "Voleeo bundles map to core types directly — use `plan`".into(),
        )),
    }
}

/// Parse + select + build: the persistence plan for the chosen nodes
/// (`selected` = positional ids from `preview`; `None` keeps everything).
pub fn plan(
    format: ImportFormat,
    content: &str,
    selected: Option<&[String]>,
    workspace_id: &str,
    order_base: f64,
) -> Result<ConvertedPlan, ImportError> {
    if format == ImportFormat::Voleeo {
        return voleeo::plan(content, selected, workspace_id, order_base);
    }
    let col = select(parse(format, content)?, selected);
    Ok(build_plan(workspace_id, order_base, &col))
}

/// Parse + build the preview tree the UI renders for endpoint selection.
pub fn preview(format: ImportFormat, content: &str) -> Result<ImportPreview, ImportError> {
    if format == ImportFormat::Voleeo {
        return voleeo::preview(content);
    }
    let col = parse(format, content)?;
    Ok(ImportPreview {
        format,
        format_version: col.version.clone(),
        suggested_name: col.name.clone(),
        tree: preview_nodes(&col.items),
        environments: (!col.variables.is_empty())
            .then(|| ("global".to_string(), col.variables.len() as u32))
            .into_iter()
            .chain(
                col.environments
                    .iter()
                    .map(|e| (e.name.clone(), e.variables.len() as u32)),
            )
            .collect(),
        warnings: col.warnings.clone(),
    })
}

/// Drop everything not in `selected` (positional ids from `preview`). `None`
/// keeps the whole collection.
pub fn select(mut col: ImportedCollection, selected: Option<&[String]>) -> ImportedCollection {
    if let Some(ids) = selected {
        let set: HashSet<String> = ids.iter().cloned().collect();
        col.items = filter_items(&col.items, &set);
    }
    col
}

/// What `import_preview` returns — a tree the UI shows with checkboxes.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ImportPreview {
    pub format: ImportFormat,
    /// Source spec version (e.g. `3.0.3`) when the format exposes one.
    pub format_version: Option<String>,
    pub suggested_name: String,
    pub tree: Vec<ImportNode>,
    /// What lands in environments: `(name, variable count)`; "global" is the
    /// collection's own variables, merged into the Global env.
    pub environments: Vec<(String, u32)>,
    pub warnings: Vec<String>,
}

/// Where a commit lands: a fresh workspace or an existing one (optionally under
/// a parent folder).
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, specta::Type)]
#[serde(tag = "kind", content = "data", rename_all = "snake_case")]
pub enum ImportDest {
    NewWorkspace {
        name: String,
        encrypted: bool,
    },
    ExistingWorkspace {
        workspace_id: String,
        parent_folder_id: Option<String>,
    },
}

/// Result of a commit — counts + any warnings to surface.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ImportSummary {
    pub workspace_id: String,
    pub folders_created: u32,
    pub requests_created: u32,
    pub variables_created: u32,
    pub warnings: Vec<String>,
}
