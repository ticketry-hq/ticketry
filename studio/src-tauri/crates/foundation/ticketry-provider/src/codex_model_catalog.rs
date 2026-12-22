//! Read the model list that `codex debug models` prints.

use std::collections::BTreeSet;

use serde::Deserialize;

use crate::{DiscoveredModel, ProviderError, ProviderErrorCode};

// The saved catalog's column widths.
const MAX_MODEL_NAME: usize = 255;
const MAX_EFFORT_NAME: usize = 32;

/// The visibility Codex gives the models it offers in its own picker.
const OFFERED: &str = "list";

#[derive(Deserialize)]
struct ModelCatalog {
    models: Vec<CatalogModel>,
}

#[derive(Deserialize)]
struct CatalogModel {
    slug: String,
    visibility: String,
    supported_reasoning_levels: Vec<CatalogReasoningLevel>,
}

#[derive(Deserialize)]
struct CatalogReasoningLevel {
    effort: String,
}

pub(crate) fn parse(output: &[u8]) -> Result<Vec<DiscoveredModel>, ProviderError> {
    let catalog: ModelCatalog = serde_json::from_slice(output)
        .map_err(|_| invalid("Codex returned a model list Ticketry could not read."))?;
    let mut names = BTreeSet::new();
    let mut models = Vec::new();
    for model in catalog.models {
        if model.visibility != OFFERED {
            continue;
        }
        if !is_name(&model.slug, MAX_MODEL_NAME) || !names.insert(model.slug.clone()) {
            return Err(invalid(
                "Codex returned a model list with an invalid model name.",
            ));
        }
        models.push(DiscoveredModel {
            efforts: efforts(model.supported_reasoning_levels)?,
            name: model.slug,
        });
    }
    if models.is_empty() {
        return Err(invalid("Codex returned no models."));
    }
    Ok(models)
}

fn efforts(levels: Vec<CatalogReasoningLevel>) -> Result<Vec<String>, ProviderError> {
    let mut efforts = Vec::with_capacity(levels.len());
    for level in levels {
        if !is_name(&level.effort, MAX_EFFORT_NAME) || efforts.contains(&level.effort) {
            return Err(invalid(
                "Codex returned a model list with an invalid reasoning level.",
            ));
        }
        efforts.push(level.effort);
    }
    Ok(efforts)
}

fn is_name(value: &str, limit: usize) -> bool {
    !value.is_empty()
        && value.len() <= limit
        && value.trim() == value
        && !value.chars().any(char::is_control)
}

fn invalid(message: &str) -> ProviderError {
    ProviderError::new(ProviderErrorCode::InvalidModelCatalog, message)
}
