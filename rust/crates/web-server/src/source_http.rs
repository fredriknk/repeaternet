use std::{fs, sync::Arc};

use axum::{
    Json,
    body::Bytes,
    extract::{Multipart, Path, Query, State, multipart::MultipartRejection},
    http::StatusCode,
    response::{IntoResponse, Response},
};
use repeaternet_providers::{
    shared_cache_directory,
    sources::{
        Product, ProviderRegistry, TerrainDownloader, ValidationIssue, linked,
        valid_local_filename, validate_local_upload,
    },
};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::{
    api::{ApiError, ApiResult, ObjectBody, Workspace},
    catalog::AppState,
    provider_http, route_inputs,
    terrain_http::{
        UPLOAD_LIMIT, admit_upload, create_plain_directory, stage_tile_upload, terrain_invalid,
    },
};

fn decode(body: &[u8]) -> Result<Value, Vec<ValidationIssue>> {
    serde_json::from_slice(body).map_err(|error| {
        vec![ValidationIssue {
            path: ".".into(),
            message: format!(
                "Invalid JSON at line {}, column {}",
                error.line(),
                error.column()
            ),
        }]
    })
}

pub async fn get(State(app): State<AppState>) -> ApiResult<Json<Value>> {
    tokio::task::spawn_blocking(move || Ok(Json(app.provider_snapshot()?.view())))
        .await
        .map_err(ApiError::internal)?
}

pub async fn put(State(app): State<AppState>, body: Bytes) -> ApiResult<Response> {
    tokio::task::spawn_blocking(move || {
        let mut registry = app.providers.lock().expect("provider registry lock");
        let current = ProviderRegistry::load(&app.data_directory).map_err(ApiError::internal)?;
        let custom = match decode(&body).and_then(|json| current.validate_edit(&json)) {
            Ok(custom) => custom,
            Err(issues) => {
                return Ok((
                    StatusCode::BAD_REQUEST,
                    Json(json!({
                        "error": "Invalid data source definitions", "issues": issues
                    })),
                )
                    .into_response());
            }
        };
        ProviderRegistry::save_custom(&app.data_directory, &custom).map_err(ApiError::internal)?;
        *registry =
            Arc::new(ProviderRegistry::load(&app.data_directory).map_err(ApiError::internal)?);
        Ok(Json(registry.view()).into_response())
    })
    .await
    .map_err(ApiError::internal)?
}

pub async fn validate(State(app): State<AppState>, body: Bytes) -> ApiResult<Json<Value>> {
    tokio::task::spawn_blocking(move || {
        let registry = app.provider_snapshot()?;
        let issues = decode(&body)
            .and_then(|json| registry.validate_edit(&json))
            .err()
            .unwrap_or_default();
        Ok(Json(json!({"ok": issues.is_empty(), "issues": issues})))
    })
    .await
    .map_err(ApiError::internal)?
}

pub async fn probe(
    State(app): State<AppState>,
    Path(id): Path<String>,
    ObjectBody(body): ObjectBody,
) -> ApiResult<Json<Value>> {
    let at = route_inputs::coordinate(
        body.get("latitude").unwrap_or(&Value::Null),
        body.get("longitude").unwrap_or(&Value::Null),
        "Test point",
    )
    .map_err(|error| ApiError::new(StatusCode::BAD_REQUEST, error.detail()))?;
    let permit = app.scheduler.reserve_worker()?;
    tokio::task::spawn_blocking(move || {
        let _permit = permit;
        let snapshot = app.provider_snapshot()?;
        snapshot
            .provider(&id)
            .map_err(|error| ApiError::new(StatusCode::BAD_REQUEST, error.to_string()))?;
        let downloader = TerrainDownloader::new(
            snapshot,
            shared_cache_directory(&app.data_directory),
            app.terrain_limits,
        )
        .map_err(terrain_invalid)?;
        Ok(Json(json!(
            downloader.probe(&id, at).map_err(terrain_invalid)?
        )))
    })
    .await
    .map_err(ApiError::internal)?
}

pub async fn preview(
    State(app): State<AppState>,
    workspace: Workspace,
    ObjectBody(body): ObjectBody,
) -> ApiResult<Json<Value>> {
    provider_http::preview_sources(app, workspace, Value::Object(body)).await
}

#[derive(Deserialize)]
pub struct FileProduct {
    product: Product,
}

fn bad_file(error: impl std::fmt::Display) -> ApiError {
    ApiError::field(StatusCode::BAD_REQUEST, "file", error.to_string())
}

pub async fn files(
    State(app): State<AppState>,
    Path(id): Path<String>,
    Query(query): Query<FileProduct>,
) -> ApiResult<Json<Value>> {
    tokio::task::spawn_blocking(move || {
        let snapshot = app.provider_snapshot()?;
        let files = snapshot.local_files(&id, query.product).map_err(bad_file)?;
        Ok(Json(json!({"files": files})))
    })
    .await
    .map_err(ApiError::internal)?
}

pub async fn upload_file(
    State(app): State<AppState>,
    workspace: Workspace,
    Path(id): Path<String>,
    Query(query): Query<FileProduct>,
    multipart: Result<Multipart, MultipartRejection>,
) -> ApiResult<Json<Value>> {
    let product = query.product;
    let lookup_id = id.clone();
    let (directory, staged, admission) = workspace
        .run(app.clone(), move |app, _, session| {
            let admission = admit_upload(app, session)?;
            let registry = app.providers.lock().expect("provider registry lock");
            let current =
                ProviderRegistry::load(&app.data_directory).map_err(ApiError::internal)?;
            let directory = current
                .local_directory(&lookup_id, product)
                .map_err(bad_file)?;
            create_plain_directory(directory.parent().expect("local sources root"))?;
            create_plain_directory(&directory)?;
            let staged = tempfile::Builder::new()
                .prefix(".terrain-upload-")
                .tempfile_in(&directory)
                .map_err(ApiError::internal)?;
            drop(registry);
            Ok((directory, staged, admission))
        })
        .await?;
    let (staged, name) = stage_tile_upload(staged, multipart, UPLOAD_LIMIT).await?;
    if !valid_local_filename(&name) {
        return Err(bad_file(
            "Use a GeoTIFF filename without path separators or ..",
        ));
    }
    tokio::task::spawn_blocking(move || {
        let _admission = admission;
        validate_local_upload(&staged).map_err(bad_file)?;
        let _guard = app.providers.lock().expect("provider registry lock");
        let current = ProviderRegistry::load(&app.data_directory).map_err(ApiError::internal)?;
        if current.local_directory(&id, product).map_err(bad_file)? != directory {
            return Err(ApiError::conflict(
                "The local source directory changed; upload again",
            ));
        }
        let path = directory.join(&name);
        staged.persist_noclobber(path).map_err(|error| {
            if error.error.kind() == std::io::ErrorKind::AlreadyExists {
                ApiError::conflict("A GeoTIFF with that name already exists")
            } else {
                ApiError::internal(error)
            }
        })?;
        Ok(Json(json!({"name": name})))
    })
    .await
    .map_err(ApiError::internal)?
}

pub async fn delete_file(
    State(app): State<AppState>,
    Path((id, name)): Path<(String, String)>,
    Query(query): Query<FileProduct>,
) -> ApiResult<Json<Value>> {
    if !valid_local_filename(&name) {
        return Err(bad_file(
            "Use a GeoTIFF filename without path separators or ..",
        ));
    }
    tokio::task::spawn_blocking(move || {
        let _guard = app.providers.lock().expect("provider registry lock");
        let current = ProviderRegistry::load(&app.data_directory).map_err(ApiError::internal)?;
        let directory = current
            .local_directory(&id, query.product)
            .map_err(bad_file)?;
        let path = directory.join(name);
        let metadata = fs::symlink_metadata(&path).map_err(|error| {
            if error.kind() == std::io::ErrorKind::NotFound {
                ApiError::missing("GeoTIFF file not found")
            } else {
                ApiError::internal(error)
            }
        })?;
        if linked(&metadata) || !metadata.is_file() {
            return Err(ApiError::missing("GeoTIFF file not found"));
        }
        fs::remove_file(path).map_err(ApiError::internal)?;
        Ok(Json(json!({"ok": true})))
    })
    .await
    .map_err(ApiError::internal)?
}
