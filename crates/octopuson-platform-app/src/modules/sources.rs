//! The Sources page: own keys, own key or credits per source, budgets, spending.

use octopuson_cloud::SourceMode;
use octopuson_platform::UsageRow;
use serde::Deserialize;

use crate::AppError;
use crate::router::{Context, NoArgs, Router};
use crate::sources::{ProviderInfo, SourceUnits};
use crate::writing_server::WritingServer;

fn list_providers(context: &Context<'_>, _: NoArgs) -> Result<Vec<ProviderInfo>, AppError> {
    context.workspace.providers()
}

#[derive(Debug, Deserialize)]
struct SetKey {
    provider: String,
    name: String,
    value: String,
}

fn set_key(context: &Context<'_>, arguments: SetKey) -> Result<(), AppError> {
    context
        .workspace
        .set_key(&arguments.provider, &arguments.name, &arguments.value)
}

#[derive(Debug, Deserialize)]
struct RemoveKey {
    provider: String,
    name: String,
}

fn remove_key(context: &Context<'_>, arguments: RemoveKey) -> Result<(), AppError> {
    context
        .workspace
        .remove_key(&arguments.provider, &arguments.name)
}

#[derive(Debug, Deserialize)]
struct SetMode {
    provider: String,
    mode: SourceMode,
}

fn set_source_mode(context: &Context<'_>, arguments: SetMode) -> Result<(), AppError> {
    context
        .workspace
        .set_source_mode(&arguments.provider, arguments.mode)
}

#[derive(Debug, Deserialize)]
struct SetBudget {
    provider: String,
    usd: Option<f64>,
}

fn set_budget(context: &Context<'_>, arguments: SetBudget) -> Result<(), AppError> {
    context
        .workspace
        .set_budget(&arguments.provider, arguments.usd)
}

#[derive(Debug, Deserialize)]
struct SetUnitPrice {
    provider: String,
    usd_per_thousand: Option<f64>,
}

fn set_unit_price(context: &Context<'_>, arguments: SetUnitPrice) -> Result<(), AppError> {
    context
        .workspace
        .set_unit_price(&arguments.provider, arguments.usd_per_thousand)
}

#[derive(Debug, Deserialize)]
struct ProviderArg {
    provider: String,
}

fn source_units(context: &Context<'_>, arguments: ProviderArg) -> Result<SourceUnits, AppError> {
    context.workspace.source_units(&arguments.provider)
}

#[derive(Debug, Deserialize)]
struct SaveServer {
    /// `None` forgets the server (its key stays, bound to its old address).
    server: Option<WritingServer>,
}

/// Sets the OpenAI-compatible server AI writing can use; gives it back cleaned.
fn save_writing_server(
    context: &Context<'_>,
    arguments: SaveServer,
) -> Result<Option<WritingServer>, AppError> {
    Ok(context
        .workspace
        .update_settings(|settings| settings.writing_server = arguments.server)?
        .writing_server)
}

/// The models the writing server offers, asked for free.
#[derive(Debug, serde::Serialize)]
struct ServerModels {
    models: Vec<String>,
}

fn check_writing_server(context: &Context<'_>, _: NoArgs) -> Result<ServerModels, AppError> {
    Ok(ServerModels {
        models: context.workspace.writing_server_models()?,
    })
}

fn usage(context: &Context<'_>, _: NoArgs) -> Result<Vec<UsageRow>, AppError> {
    Ok(context.workspace.store()?.usage()?)
}

/// Adds the commands.
pub fn register(router: &mut Router) {
    router.add("list_providers", list_providers);
    router.add("set_key", set_key);
    router.add("save_writing_server", save_writing_server);
    router.add("check_writing_server", check_writing_server);
    router.add("remove_key", remove_key);
    router.add("set_source_mode", set_source_mode);
    router.add("set_budget", set_budget);
    router.add("set_unit_price", set_unit_price);
    router.add("source_units", source_units);
    router.add("usage", usage);
}
