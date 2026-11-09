//! Projects: the site, its market, competitors and brand names every module works on.

use octopuson_platform::{ProjectMemory, ProjectRow, ProjectSpec};
use serde::Deserialize;

use crate::router::{Context, NoArgs, Router};
use crate::{AppError, now};

fn list_projects(context: &Context<'_>, _: NoArgs) -> Result<Vec<ProjectRow>, AppError> {
    Ok(context.workspace.store()?.projects()?)
}

#[derive(Debug, Deserialize)]
struct ById {
    id: i64,
}

fn get_project(context: &Context<'_>, arguments: ById) -> Result<ProjectRow, AppError> {
    Ok(context.workspace.store()?.project(arguments.id)?)
}

#[derive(Debug, Deserialize)]
struct Create {
    spec: ProjectSpec,
}

fn create_project(context: &Context<'_>, arguments: Create) -> Result<ProjectRow, AppError> {
    Ok(context
        .workspace
        .store()?
        .create_project(&arguments.spec, &now())?)
}

#[derive(Debug, Deserialize)]
struct Update {
    id: i64,
    spec: ProjectSpec,
}

fn update_project(context: &Context<'_>, arguments: Update) -> Result<ProjectRow, AppError> {
    Ok(context
        .workspace
        .store()?
        .update_project(arguments.id, &arguments.spec, &now())?)
}

fn delete_project(context: &Context<'_>, arguments: ById) -> Result<(), AppError> {
    super::audit::delete_crawls(context.workspace, arguments.id)?;
    Ok(context.workspace.store()?.delete_project(arguments.id)?)
}

#[derive(Debug, Deserialize)]
struct ProjectAsk {
    project_id: i64,
}

/// What the project's people and assistants keep about its business.
fn project_memory(context: &Context<'_>, ask: ProjectAsk) -> Result<ProjectMemory, AppError> {
    Ok(context.workspace.store()?.project_memory(ask.project_id)?)
}

#[derive(Debug, Deserialize)]
struct SaveMemory {
    project_id: i64,
    /// Markdown; empty forgets it.
    text: String,
}

fn save_project_memory(context: &Context<'_>, ask: SaveMemory) -> Result<ProjectMemory, AppError> {
    Ok(context
        .workspace
        .store()?
        .set_project_memory(ask.project_id, &ask.text, &now())?)
}

#[derive(Debug, Deserialize)]
struct Note {
    project_id: i64,
    note: String,
}

/// Adds a dated line to the memory (what an assistant learned or was told).
fn note_project_memory(context: &Context<'_>, ask: Note) -> Result<ProjectMemory, AppError> {
    Ok(context
        .workspace
        .store()?
        .note_project_memory(ask.project_id, &ask.note, &now())?)
}

/// Adds the commands.
pub fn register(router: &mut Router) {
    router.add("list_projects", list_projects);
    router.add("get_project", get_project);
    router.add("create_project", create_project);
    router.add("update_project", update_project);
    router.add("delete_project", delete_project);
    router.add("project_memory", project_memory);
    router.add("save_project_memory", save_project_memory);
    router.add("note_project_memory", note_project_memory);
}
