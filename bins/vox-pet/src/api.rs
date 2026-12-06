//! HTTP API, version 1. Every route except `/v1/health` needs a caller.

use std::sync::Arc;

use axum::Json;
use axum::extract::{Path, State as AxState};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use pet_core::{Millis, Pet, Species};
use utoipa::OpenApi;

use crate::State;
use crate::auth::Owner;
use crate::db::{self, PetRow};
pub use pet_api::*;

/// The rules of a species, if it exists.
pub fn species(id: &str) -> Option<Species> {
    STARTER_SPECIES.contains(&id).then(|| Species::starter(id))
}

/// The API's routes.
pub fn router(state: Arc<State>) -> axum::Router {
    axum::Router::new()
        .route("/v1/health", get(health))
        .route("/v1/species", get(list_species))
        .route("/v1/pets", get(list_pets).post(adopt))
        .route("/v1/pets/{id}", get(get_pet))
        .route("/v1/pets/{id}/actions", post(act))
        .route("/v1/me", axum::routing::delete(delete_me))
        .route("/v1/me/reminders", get(get_reminders).put(put_reminders))
        .route("/v1/devices", post(add_device).delete(remove_device))
        .route("/v1/push", get(push_config))
        .with_state(state)
}

/// The OpenAPI document, generated from the handlers and types below.
#[derive(OpenApi)]
#[openapi(
    info(
        title = "vox.pet API",
        version = "1",
        description = "Pets, care actions and growth. Rules are pet-core's; times are Unix milliseconds."
    ),
    paths(
        health,
        list_species,
        list_pets,
        adopt,
        get_pet,
        act,
        delete_me,
        get_reminders,
        put_reminders,
        add_device,
        remove_device,
        push_config
    ),
    components(schemas(ErrorBody, ActionRefused))
)]
pub struct ApiDoc;

/// An error response.
#[derive(Debug)]
pub struct ApiError {
    status: StatusCode,
    body: ErrorBody,
}

impl ApiError {
    fn new(status: StatusCode, error: &str, message: impl Into<String>) -> Self {
        ApiError {
            status,
            body: ErrorBody {
                error: error.into(),
                message: message.into(),
            },
        }
    }

    /// 401: no valid caller.
    pub fn unauthorized(message: impl Into<String>) -> Self {
        Self::new(StatusCode::UNAUTHORIZED, "unauthorized", message)
    }

    fn not_found() -> Self {
        Self::new(StatusCode::NOT_FOUND, "not_found", "no such pet")
    }

    fn bad_request(error: &str, message: impl Into<String>) -> Self {
        Self::new(StatusCode::BAD_REQUEST, error, message)
    }

    fn internal(e: impl std::fmt::Display) -> Self {
        eprintln!("vox-pet: internal error: {e}");
        Self::new(
            StatusCode::INTERNAL_SERVER_ERROR,
            "internal",
            "something went wrong",
        )
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (self.status, Json(self.body)).into_response()
    }
}

impl From<rusqlite::Error> for ApiError {
    fn from(e: rusqlite::Error) -> Self {
        ApiError::internal(e)
    }
}

fn view(row: &PetRow, now: Millis) -> Result<PetView, ApiError> {
    let sp = species(&row.species)
        .ok_or_else(|| ApiError::internal(format!("unknown species {}", row.species)))?;
    Ok(PetView {
        urn: format!("urn:vox:pet:{}", row.id),
        id: row.id.clone(),
        name: row.name.clone(),
        name_state: row.name_state,
        species: row.species.clone(),
        adopted_at: row.adopted_at,
        snapshot: row.snapshot.clone(),
        status: row.snapshot.status(&sp, now),
        server_time: now,
    })
}

/// Runs a database closure off the async threads.
async fn with_db<T: Send + 'static>(
    state: &Arc<State>,
    f: impl FnOnce(&rusqlite::Connection) -> Result<T, ApiError> + Send + 'static,
) -> Result<T, ApiError> {
    let state = state.clone();
    tokio::task::spawn_blocking(move || {
        let db = state
            .db
            .lock()
            .map_err(|_| ApiError::internal("database lock poisoned"))?;
        f(&db)
    })
    .await
    .map_err(ApiError::internal)?
}

fn new_id() -> Result<String, ApiError> {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).map_err(ApiError::internal)?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

/// Checks a pet name and returns it trimmed.
pub fn clean_name(name: &str) -> Result<String, ApiError> {
    pet_api::check_name(name).map_err(|why| ApiError::bad_request("bad_name", why))
}

/// Liveness check.
#[utoipa::path(get, path = "/v1/health", responses((status = 200, description = "Up", body = String)))]
async fn health() -> &'static str {
    "ok"
}

/// Species available to adopt, with the rules clients need to predict.
#[utoipa::path(get, path = "/v1/species",
    responses((status = 200, body = SpeciesList), (status = 401, body = ErrorBody)))]
async fn list_species(_owner: Owner) -> Json<SpeciesList> {
    Json(SpeciesList {
        species: STARTER_SPECIES
            .iter()
            .map(|id| Species::starter(*id))
            .collect(),
    })
}

/// Lists the caller's pets.
#[utoipa::path(get, path = "/v1/pets",
    responses((status = 200, body = PetList), (status = 401, body = ErrorBody)))]
async fn list_pets(
    AxState(state): AxState<Arc<State>>,
    Owner(owner): Owner,
) -> Result<Json<PetList>, ApiError> {
    let now = (state.clock)();
    let rows = with_db(&state, move |db| Ok(db::list_owned(db, &owner)?)).await?;
    let pets = rows
        .iter()
        .map(|r| view(r, now))
        .collect::<Result<_, _>>()?;
    Ok(Json(PetList { pets }))
}

/// Adopts a new egg.
#[utoipa::path(post, path = "/v1/pets", request_body = Adopt,
    responses((status = 201, body = PetView), (status = 400, body = ErrorBody),
              (status = 401, body = ErrorBody), (status = 409, description = "Pet limit reached", body = ErrorBody)))]
async fn adopt(
    AxState(state): AxState<Arc<State>>,
    Owner(owner): Owner,
    Json(req): Json<Adopt>,
) -> Result<(StatusCode, Json<PetView>), ApiError> {
    if species(&req.species).is_none() {
        return Err(ApiError::bad_request(
            "unknown_species",
            format!("no species {:?}", req.species),
        ));
    }
    let name = clean_name(&req.name)?;
    let id = new_id()?;
    let now = (state.clock)();
    let row = PetRow {
        id,
        owner,
        species: req.species,
        name,
        name_state: NameState::Pending,
        snapshot: Pet::adopt(now),
        adopted_at: now,
    };
    let stored = row.clone();
    with_db(&state, move |db| {
        if db::count_owned(db, &stored.owner)? >= MAX_PETS_PER_OWNER {
            return Err(ApiError::new(
                StatusCode::CONFLICT,
                "pet_limit",
                format!("alpha allows {MAX_PETS_PER_OWNER} pets"),
            ));
        }
        Ok(db::insert(db, &stored)?)
    })
    .await?;
    Ok((StatusCode::CREATED, Json(view(&row, now)?)))
}

/// Reads one of the caller's pets.
#[utoipa::path(get, path = "/v1/pets/{id}", params(("id" = String, Path, description = "Pet id")),
    responses((status = 200, body = PetView), (status = 401, body = ErrorBody), (status = 404, body = ErrorBody)))]
async fn get_pet(
    AxState(state): AxState<Arc<State>>,
    Owner(owner): Owner,
    Path(id): Path<String>,
) -> Result<Json<PetView>, ApiError> {
    let now = (state.clock)();
    let row = with_db(&state, move |db| {
        db::get_owned(db, &id, &owner)?.ok_or_else(ApiError::not_found)
    })
    .await?;
    Ok(Json(view(&row, now)?))
}

/// The result of a care action.
pub enum ActResult {
    /// Applied.
    Done(Box<PetView>),
    /// Refused by the rules.
    Refused(Box<ActionRefused>),
}

impl IntoResponse for ActResult {
    fn into_response(self) -> Response {
        match self {
            ActResult::Done(v) => Json(*v).into_response(),
            ActResult::Refused(r) => (StatusCode::CONFLICT, Json(*r)).into_response(),
        }
    }
}

/// Applies a care action at server time.
#[utoipa::path(post, path = "/v1/pets/{id}/actions", params(("id" = String, Path, description = "Pet id")), request_body = Act,
    responses((status = 200, body = PetView), (status = 401, body = ErrorBody), (status = 404, body = ErrorBody),
              (status = 409, description = "Refused: cooldown, not available at this stage", body = ActionRefused)))]
async fn act(
    AxState(state): AxState<Arc<State>>,
    Owner(owner): Owner,
    Path(id): Path<String>,
    Json(req): Json<Act>,
) -> Result<ActResult, ApiError> {
    let clock = state.clock.clone();
    with_db(&state, move |db| {
        // Read the clock under the lock so actions on one pet are ordered.
        let now = clock();
        let mut row = db::get_owned(db, &id, &owner)?.ok_or_else(ApiError::not_found)?;
        let sp = species(&row.species)
            .ok_or_else(|| ApiError::internal(format!("unknown species {}", row.species)))?;
        match row.snapshot.apply(&sp, req.action, now) {
            Ok(next) => {
                db::save_action(db, &row.id, &next, req.action, now)?;
                row.snapshot = next;
                Ok(ActResult::Done(Box::new(view(&row, now)?)))
            }
            Err(refused) => Ok(ActResult::Refused(Box::new(ActionRefused {
                error: "action_refused".into(),
                refused,
                pet: view(&row, now)?,
            }))),
        }
    })
    .await
}

/// Deletes everything vox.pet stores about the caller (account deletion,
/// GDPR erasure). Called by the apps and by vox.directory when an account
/// is deleted.
#[utoipa::path(delete, path = "/v1/me", responses((status = 204, description = "Deleted"), (status = 401, body = ErrorBody)))]
async fn delete_me(
    AxState(state): AxState<Arc<State>>,
    Owner(owner): Owner,
) -> Result<StatusCode, ApiError> {
    with_db(&state, move |db| Ok(db::delete_owner(db, &owner)?)).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// The caller's reminder settings (defaults until they are set).
#[utoipa::path(get, path = "/v1/me/reminders",
    responses((status = 200, body = ReminderPrefs), (status = 401, body = ErrorBody)))]
async fn get_reminders(
    AxState(state): AxState<Arc<State>>,
    Owner(owner): Owner,
) -> Result<Json<ReminderPrefs>, ApiError> {
    Ok(Json(
        with_db(&state, move |db| Ok(db::reminder_prefs(db, &owner)?)).await?,
    ))
}

/// Sets the caller's reminder settings.
#[utoipa::path(put, path = "/v1/me/reminders", request_body = ReminderPrefs,
    responses((status = 200, body = ReminderPrefs), (status = 400, body = ErrorBody), (status = 401, body = ErrorBody)))]
async fn put_reminders(
    AxState(state): AxState<Arc<State>>,
    Owner(owner): Owner,
    Json(prefs): Json<ReminderPrefs>,
) -> Result<Json<ReminderPrefs>, ApiError> {
    prefs
        .check()
        .map_err(|why| ApiError::bad_request("bad_prefs", why))?;
    with_db(&state, move |db| {
        Ok(db::set_reminder_prefs(db, &owner, &prefs)?)
    })
    .await?;
    Ok(Json(prefs))
}

fn check_device(device: &Device) -> Result<(), ApiError> {
    if device.token.is_empty() || device.token.len() > MAX_DEVICE_TOKEN {
        return Err(ApiError::bad_request(
            "bad_device",
            format!("a device token is 1 to {MAX_DEVICE_TOKEN} bytes"),
        ));
    }
    if device.platform == Platform::WebPush {
        WebPushSubscription::parse(&device.token)
            .map_err(|e| ApiError::bad_request("bad_device", e))?;
    }
    Ok(())
}

/// How to subscribe to reminders on this server.
#[utoipa::path(get, path = "/v1/push", responses((status = 200, body = PushConfig)))]
async fn push_config(AxState(state): AxState<Arc<State>>) -> Json<PushConfig> {
    Json(PushConfig {
        web_push_key: state.web_push_key.get().cloned(),
    })
}

/// Registers a device for reminders. Registering is consent to reminders on it.
#[utoipa::path(post, path = "/v1/devices", request_body = Device,
    responses((status = 204, description = "Registered"), (status = 400, body = ErrorBody), (status = 401, body = ErrorBody)))]
async fn add_device(
    AxState(state): AxState<Arc<State>>,
    Owner(owner): Owner,
    Json(device): Json<Device>,
) -> Result<StatusCode, ApiError> {
    check_device(&device)?;
    let now = (state.clock)();
    with_db(&state, move |db| {
        Ok(db::add_device(db, &owner, &device, now)?)
    })
    .await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Stops reminders on a device (sign out, or the person turned them off there).
#[utoipa::path(delete, path = "/v1/devices", request_body = Device,
    responses((status = 204, description = "Removed"), (status = 401, body = ErrorBody), (status = 404, body = ErrorBody)))]
async fn remove_device(
    AxState(state): AxState<Arc<State>>,
    Owner(owner): Owner,
    Json(device): Json<Device>,
) -> Result<StatusCode, ApiError> {
    let found = with_db(&state, move |db| {
        Ok(db::remove_device(db, &owner, &device)?)
    })
    .await?;
    if found {
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err(ApiError::new(
            StatusCode::NOT_FOUND,
            "not_found",
            "no such device",
        ))
    }
}
